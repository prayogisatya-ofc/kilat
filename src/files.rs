//! Indeks nama file di memori. Dipindai paralel, disimpan ke disk supaya
//! peluncuran berikutnya langsung siap.

use crate::{matcher, model::Kind};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const VERSION: u32 = 1;
const MAX_ENTRIES: usize = 3_000_000;

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Entry {
    off: u32,
    len: u16,
    pub kind: Kind,
    dir: u32,
    pub mtime: u32,
    mask: u64,
}

#[derive(Serialize, Deserialize)]
struct Dir {
    path: String,
    /// Panjang awalan akar, yang tidak ikut dicocokkan.
    root: u16,
    depth: u8,
}

#[derive(Default, Serialize, Deserialize)]
pub struct FileIndex {
    version: u32,
    names: String,
    dirs: Vec<Dir>,
    pub entries: Vec<Entry>,
    #[serde(skip)]
    low: String,
    #[serde(skip)]
    dirs_low: Vec<String>,
}

struct Batch {
    path: String,
    root: u16,
    depth: u8,
    names: String,
    files: Vec<(u16, Kind, u32)>,
}

pub struct Options {
    pub roots: Vec<PathBuf>,
    pub skip: Vec<String>,
    pub hidden: bool,
}

const SKIP: &[&str] = &[
    "node_modules",
    "__pycache__",
    "venv",
    ".venv",
    ".git",
    ".cache",
    ".cargo",
    ".rustup",
    ".npm",
    "AppData",
    "Application Data",
    "$RECYCLE.BIN",
    "$Recycle.Bin",
    "System Volume Information",
    "lost+found",
    "bower_components",
];
/// Hanya dilewati kalau persis di akar drive.
const SKIP_AT_DRIVE: &[&str] = &["Windows", "Program Files", "Program Files (x86)", "ProgramData", "Recovery", "proc", "sys", "dev", "run"];

fn skip_dir(parent: &Path, name: &str, o: &Options) -> bool {
    SKIP.contains(&name)
        || o.skip.iter().any(|s| s.eq_ignore_ascii_case(name))
        || (parent.parent().is_none() && SKIP_AT_DRIVE.contains(&name))
        || (name == "target" && parent.join("Cargo.toml").exists())
        || (name == "snap" && dirs::home_dir().is_some_and(|h| h == parent))
}

impl FileIndex {
    pub fn build(o: &Options) -> FileIndex {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
        let out = Mutex::new(Vec::<Batch>::new());
        let count = AtomicUsize::new(0);
        // Kolam sendiri, supaya pencarian tetap gesit selagi pemindaian jalan.
        if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
            pool.scope(|s| {
                for r in &o.roots {
                    let Some(rs) = r.to_str() else { continue };
                    let rl = rs.len().min(u16::MAX as usize) as u16;
                    let (r, out, count) = (r.clone(), &out, &count);
                    s.spawn(move |s| walk(s, r, rl, 0, o, out, count));
                }
            });
        }
        let mut batches = out.into_inner().unwrap_or_default();
        batches.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        // Akar yang bertumpuk tidak boleh menghasilkan entri ganda.
        batches.dedup_by(|a, b| a.path == b.path);
        let mut ix = FileIndex { version: VERSION, ..Default::default() };
        for b in batches {
            if ix.names.len() + b.names.len() > u32::MAX as usize {
                break;
            }
            let dir = ix.dirs.len() as u32;
            let mut off = ix.names.len();
            ix.names.push_str(&b.names);
            for (len, kind, mtime) in b.files {
                let end = off + len as usize;
                let mask = matcher::mask(&matcher::lower_same_len(&ix.names[off..end]));
                ix.entries.push(Entry { off: off as u32, len, kind, dir, mtime, mask });
                off = end;
            }
            ix.dirs.push(Dir { path: b.path, root: b.root, depth: b.depth });
        }
        ix.finish();
        ix
    }

    fn finish(&mut self) {
        self.low = matcher::lower_same_len(&self.names);
        self.dirs_low = self.dirs.par_iter().map(|d| matcher::lower_same_len(&d.path)).collect();
    }

    pub fn save(&self, p: &Path) -> std::io::Result<()> {
        let tmp = p.with_extension("tmp");
        let f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        postcard::to_io(self, f).map_err(std::io::Error::other)?;
        std::fs::rename(tmp, p)
    }

    pub fn load(p: &Path) -> Option<FileIndex> {
        let b = std::fs::read(p).ok()?;
        let mut ix: FileIndex = postcard::from_bytes(&b).ok()?;
        // Berkas rusak tidak boleh membuat pencarian panik.
        let ok = ix.version == VERSION
            && ix.entries.iter().all(|e| (e.dir as usize) < ix.dirs.len() && ix.names.get(e.off as usize..e.off as usize + e.len as usize).is_some())
            && ix.dirs.iter().all(|d| d.path.is_char_boundary((d.root as usize).min(d.path.len())));
        if !ok {
            return None;
        }
        ix.finish();
        Some(ix)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn name(&self, e: &Entry) -> &str {
        &self.names[e.off as usize..e.off as usize + e.len as usize]
    }
    fn low_name(&self, e: &Entry) -> &str {
        &self.low[e.off as usize..e.off as usize + e.len as usize]
    }
    pub fn dir(&self, e: &Entry) -> &str {
        &self.dirs[e.dir as usize].path
    }
    pub fn path(&self, e: &Entry) -> PathBuf {
        Path::new(self.dir(e)).join(self.name(e))
    }

    /// `slot` memetakan jenis ke wadah hasil; `None` berarti jenis itu dilewati.
    /// `boost` memberi nilai tambah dari riwayat pemakaian.
    pub fn search<const N: usize>(
        &self,
        toks: &[String],
        limits: [usize; N],
        slot: impl Fn(Kind) -> Option<usize> + Sync,
        boost: impl Fn(&Entry) -> f32 + Sync,
        stale: impl Fn() -> bool + Sync,
    ) -> [Vec<(f32, u32)>; N] {
        let empty = || std::array::from_fn::<_, N, _>(|_| Vec::new());
        if toks.is_empty() {
            return empty();
        }
        let masks: Vec<u64> = toks.iter().map(|t| matcher::mask(t)).collect();
        // Kata yang tidak ada di nama boleh cocok di nama foldernya.
        let dir_hits: Vec<u32> = if toks.len() > 1 {
            let finders: Vec<_> = toks.iter().take(32).map(|t| memchr::memmem::Finder::new(t.as_bytes())).collect();
            self.dirs_low
                .par_iter()
                .zip(&self.dirs)
                .with_min_len(1024)
                .map(|(l, d)| {
                    let tail = &l.as_bytes()[(d.root as usize).min(l.len())..];
                    finders.iter().enumerate().fold(0u32, |m, (i, f)| m | ((f.find(tail).is_some() as u32) << i))
                })
                .collect()
        } else {
            vec![]
        };
        let now = now_secs();
        const CHUNK: usize = 8192;
        self.entries
            .par_chunks(CHUNK)
            .enumerate()
            .fold(empty, |mut acc, (ci, chunk)| {
                if stale() {
                    return acc;
                }
                'e: for (i, e) in chunk.iter().enumerate() {
                    let Some(sl) = slot(e.kind) else { continue };
                    let dh = dir_hits.get(e.dir as usize).copied().unwrap_or(0);
                    let mut sum = 0.0;
                    let mut in_name = false;
                    for (k, t) in toks.iter().enumerate() {
                        let mut s = 0.0;
                        if masks[k] & !e.mask == 0 {
                            s = matcher::score_token(self.name(e), self.low_name(e), t, false, None);
                            in_name |= s > 0.0;
                        }
                        if s == 0.0 {
                            if k < 32 && dh >> k & 1 == 1 { s = 0.35 } else { continue 'e }
                        }
                        sum += s;
                    }
                    if !in_name {
                        continue;
                    }
                    let age = now.saturating_sub(e.mtime) as f32 / 86400.0;
                    let score = 100.0 * sum / toks.len() as f32 + 8.0 / (1.0 + age / 14.0) - 0.7 * self.dirs[e.dir as usize].depth.min(10) as f32
                        + match e.kind {
                            Kind::Doc => 5.0,
                            Kind::Folder => 3.0,
                            Kind::Image | Kind::Video | Kind::Audio => 2.0,
                            Kind::Code => -14.0,
                            Kind::Other => -16.0,
                            _ => 0.0,
                        }
                        + boost(e);
                    push_top(&mut acc[sl], limits[sl], (score, (ci * CHUNK + i) as u32));
                }
                acc
            })
            .reduce(empty, |mut a, b| {
                for (i, v) in b.into_iter().enumerate() {
                    for x in v {
                        push_top(&mut a[i], limits[i], x);
                    }
                }
                a
            })
    }
}

fn push_top(v: &mut Vec<(f32, u32)>, limit: usize, x: (f32, u32)) {
    if v.len() == limit && v.last().is_some_and(|l| l.0 >= x.0) {
        return;
    }
    let at = v.partition_point(|y| y.0 > x.0 || (y.0 == x.0 && y.1 < x.1));
    v.insert(at, x);
    v.truncate(limit);
}

pub fn now_secs() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32)
}

fn walk<'s>(s: &rayon::Scope<'s>, dir: PathBuf, root: u16, depth: u8, o: &'s Options, out: &'s Mutex<Vec<Batch>>, count: &'s AtomicUsize) {
    let (Some(path), Ok(rd)) = (dir.to_str(), std::fs::read_dir(&dir)) else { return };
    let mut b = Batch { path: path.to_string(), root, depth, names: String::new(), files: vec![] };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.len() > u16::MAX as usize || (!o.hidden && name.starts_with('.')) {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let md = e.metadata().ok();
        #[cfg(windows)]
        if !o.hidden {
            use std::os::windows::fs::MetadataExt;
            // Tersembunyi atau milik sistem
            if md.as_ref().is_some_and(|m| m.file_attributes() & 0x6 != 0) {
                continue;
            }
        }
        // Tautan ke folder tetap tampil, tapi tidak dimasuki, supaya tidak berputar.
        let is_dir = ft.is_dir() || (ft.is_symlink() && e.path().is_dir());
        if is_dir && skip_dir(&dir, name, o) {
            continue;
        }
        let mtime = md.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as u32);
        b.names.push_str(name);
        b.files.push((name.len() as u16, if is_dir { Kind::Folder } else { Kind::from_name(name) }, mtime));
        if ft.is_dir() && depth < 64 {
            let p = e.path();
            s.spawn(move |s| walk(s, p, root, depth + 1, o, out, count));
        }
    }
    if !b.files.is_empty()
        && count.fetch_add(b.files.len(), Ordering::Relaxed) < MAX_ENTRIES
        && let Ok(mut g) = out.lock()
    {
        g.push(b);
    }
}

/// Lama pemindaian terakhir dalam milidetik, untuk mengatur jarak pemindaian ulang.
pub static LAST_SCAN_MS: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (PathBuf, FileIndex) {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("kilat-uji-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        for f in [
            "Dokumen/Pajak/laporan 2025.pdf",
            "Dokumen/laporan pajak.docx",
            "Foto/Bali/pantai.jpg",
            "kode/node_modules/pajak.js",
            "kode/target/pajak.o",
            "kode/Cargo.toml",
            ".rahasia/pajak.txt",
            "Ünïcode/履歴書.pdf",
        ] {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let ix = FileIndex::build(&Options { roots: vec![d.clone(), d.join("Foto")], skip: vec![], hidden: false });
        (d, ix)
    }
    fn find(ix: &FileIndex, q: &str) -> Vec<String> {
        let t: Vec<String> = q.split(' ').map(matcher::lower_same_len).collect();
        let [r] = ix.search(&t, [10], |_| Some(0), |_| 0.0, || false);
        r.iter().map(|x| ix.name(&ix.entries[x.1 as usize]).to_string()).collect()
    }

    #[test]
    fn pindai_dan_cari() {
        let (d, ix) = sample();
        let r = find(&ix, "pajak");
        assert_eq!(r.len(), 2, "folder yang dilewati tidak boleh muncul: {r:?}");
        // "pajak" ada di nama folder, "2025" di nama file
        assert_eq!(find(&ix, "pajak 2025"), ["laporan 2025.pdf"]);
        assert_eq!(find(&ix, "履歴"), ["履歴書.pdf"]);
        assert_eq!(find(&ix, "pantai").len(), 1, "akar bertumpuk tidak menggandakan");
        assert!(find(&ix, "zzz").is_empty());
        let c = d.join("cache");
        ix.save(&c).unwrap();
        let ix2 = FileIndex::load(&c).unwrap();
        assert_eq!(find(&ix2, "laporan"), find(&ix, "laporan"));
        std::fs::write(&c, b"rusak").unwrap();
        assert!(FileIndex::load(&c).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn peringkat_teratas() {
        let mut v = vec![];
        for (i, s) in [3.0, 9.0, 1.0, 7.0, 9.0].into_iter().enumerate() {
            push_top(&mut v, 3, (s, i as u32));
        }
        assert_eq!(v, [(9.0, 1), (9.0, 4), (7.0, 3)]);
    }
}
