//! Menjalankan pencarian di latar belakang dan menyusun hasilnya per kelompok.

use crate::{apps::App, bookmarks::Mark, calc, config::Config, content, files::*, matcher, model::*, platform, preview::tilde, usage::Usage, web};
use eframe::egui;
use rayon::prelude::*;
use std::{
    path::Path,
    sync::{
        Arc, Condvar, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering::*},
    },
    time::{Duration, Instant},
};

pub struct Results {
    pub seq: u64,
    pub query: String,
    pub groups: Vec<Group>,
    pub toks: Vec<String>,
    pub ms: f32,
    /// Pencarian isi masih berjalan; hasil ini baru sebagian.
    pub partial: bool,
}

pub struct Shared {
    pub cfg: RwLock<Config>,
    pub apps: RwLock<Arc<Vec<App>>>,
    pub files: RwLock<Arc<FileIndex>>,
    pub marks: RwLock<Arc<Vec<Mark>>>,
    pub usage: Mutex<Usage>,
    pub indexing: AtomicBool,
    pub results: Mutex<Option<Results>>,
    seq: AtomicU64,
    want: Mutex<Option<(u64, String, Filter)>>,
    wake: Condvar,
    texts: content::Cache,
    ctx: egui::Context,
}

fn read<T>(l: &RwLock<Arc<T>>) -> Arc<T> {
    l.read().unwrap_or_else(|e| e.into_inner()).clone()
}

impl Shared {
    pub fn start(cfg: Config, ctx: egui::Context) -> Arc<Shared> {
        let s = Arc::new(Shared {
            cfg: RwLock::new(cfg),
            apps: Default::default(),
            files: Default::default(),
            marks: Default::default(),
            usage: Mutex::new(Usage::load()),
            indexing: AtomicBool::new(false),
            results: Mutex::new(None),
            seq: AtomicU64::new(0),
            want: Mutex::new(None),
            wake: Condvar::new(),
            texts: Default::default(),
            ctx,
        });
        let w = s.clone();
        std::thread::spawn(move || {
            loop {
                let (seq, q, f) = {
                    let Ok(mut g) = w.want.lock() else { return };
                    loop {
                        if let Some(x) = g.take() {
                            break x;
                        }
                        let Ok(n) = w.wake.wait(g) else { return };
                        g = n;
                    }
                };
                w.run(seq, &q, f);
            }
        });
        s
    }

    pub fn config(&self) -> Config {
        self.cfg.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Kueri baru membatalkan yang lama.
    pub fn query(&self, q: &str, f: Filter) -> u64 {
        let n = self.seq.fetch_add(1, SeqCst) + 1;
        if let Ok(mut g) = self.want.lock() {
            *g = Some((n, q.into(), f));
        }
        self.wake.notify_one();
        n
    }

    fn stale(&self, seq: u64) -> bool {
        self.seq.load(Relaxed) != seq
    }

    fn publish(&self, r: Results) {
        if !self.stale(r.seq) {
            if let Ok(mut g) = self.results.lock() {
                *g = Some(r);
            }
            self.ctx.request_repaint();
        }
    }

    /// Muat ulang aplikasi, bookmark, dan file. Aman dipanggil berkali-kali.
    pub fn reindex(self: &Arc<Self>, done: impl Fn() + Send + 'static) {
        if self.indexing.swap(true, SeqCst) {
            return;
        }
        let s = self.clone();
        std::thread::spawn(move || {
            #[cfg(windows)]
            let _com = platform::com_init();
            let set = |f: &dyn Fn()| {
                f();
                done();
                s.ctx.request_repaint();
            };
            let apps = Arc::new(crate::apps::scan());
            set(&|| *s.apps.write().unwrap_or_else(|e| e.into_inner()) = apps.clone());
            let cache = crate::config::data_dir().join("indeks.bin");
            if read(&s.files).len() == 0
                && let Some(ix) = FileIndex::load(&cache).map(Arc::new)
            {
                set(&|| *s.files.write().unwrap_or_else(|e| e.into_inner()) = ix.clone());
            }
            let marks = Arc::new(crate::bookmarks::scan());
            set(&|| *s.marks.write().unwrap_or_else(|e| e.into_inner()) = marks.clone());
            let c = s.config();
            let roots = if c.folder.is_empty() { platform::default_roots() } else { c.folder.iter().map(|f| crate::config::expand(f)).collect() };
            let mut o = Options { roots, skip: c.abaikan, hidden: c.tersembunyi };
            if read(&s.files).len() == 0 && o.roots.len() > 1 {
                // Pertama kali: folder utama dulu, drive lain menyusul.
                let first = Options { roots: vec![o.roots[0].clone()], skip: o.skip.clone(), hidden: o.hidden };
                let ix = Arc::new(FileIndex::build(&first));
                set(&|| *s.files.write().unwrap_or_else(|e| e.into_inner()) = ix.clone());
            }
            o.roots.dedup();
            let t = Instant::now();
            let ix = Arc::new(FileIndex::build(&o));
            LAST_SCAN_MS.store(t.elapsed().as_millis() as u64, Relaxed);
            set(&|| *s.files.write().unwrap_or_else(|e| e.into_inner()) = ix.clone());
            let _ = std::fs::create_dir_all(crate::config::data_dir());
            let _ = ix.save(&cache);
            s.indexing.store(false, SeqCst);
            s.ctx.request_repaint();
        });
    }

    fn run(&self, seq: u64, q: &str, f: Filter) {
        let t = Instant::now();
        let toks: Vec<String> = matcher::lower_same_len(q.trim()).split_whitespace().map(String::from).collect();
        let make = |groups, partial| Results { seq, query: q.into(), groups, toks: toks.clone(), ms: t.elapsed().as_secs_f32() * 1000.0, partial };
        if f == Filter::Inside {
            return self.inside(seq, q, &toks, &make);
        }
        let groups = if toks.is_empty() { self.idle(f) } else { self.search(seq, q, &toks, f) };
        self.publish(make(groups, false));
    }

    /// Sebelum mengetik: yang sering dipakai, lalu file terbaru.
    fn idle(&self, f: Filter) -> Vec<Group> {
        let apps = read(&self.apps);
        let ix = read(&self.files);
        let mut out = vec![];
        if matches!(f, Filter::All | Filter::Apps) {
            let n = if f == Filter::All { 7 } else { 400 };
            let mut v: Vec<Item> = vec![];
            if let Ok(u) = self.usage.lock() {
                v.extend(u.top("app:").iter().take(7).filter_map(|id| apps.iter().find(|a| a.id == id[4..])).map(|a| a.item(0.0)));
            }
            if f == Filter::All && v.len() < n {
                // Belum ada riwayat: tawarkan yang lazim dipakai.
                for k in [
                    "firefox",
                    "chrome",
                    "edge",
                    "chromium",
                    "brave",
                    "files",
                    "file explorer",
                    "terminal",
                    "code",
                    "writer",
                    "word",
                    "settings",
                    "calculator",
                    "spotify",
                    "text editor",
                ] {
                    if let Some(a) = apps.iter().find(|a| a.low.contains(k))
                        && !v.iter().any(|x| x.id[4..] == a.id)
                    {
                        v.push(a.item(0.0));
                    }
                }
            }
            for a in apps.iter() {
                if v.len() >= n {
                    break;
                }
                if !v.iter().any(|x| x.id[4..] == a.id) {
                    v.push(a.item(0.0));
                }
            }
            v.truncate(n);
            let used = self.usage.lock().is_ok_and(|u| !u.is_empty());
            out.push(Group {
                title: if f == Filter::Apps {
                    "Semua aplikasi"
                } else if used {
                    "Sering dipakai"
                } else {
                    "Aplikasi"
                },
                items: v,
            });
        }
        if f != Filter::Apps && f != Filter::Web {
            let want = |k: Kind| match f {
                Filter::Docs => k == Kind::Doc,
                Filter::Media => matches!(k, Kind::Image | Kind::Video | Kind::Audio),
                Filter::Folders => k == Kind::Folder,
                _ => matches!(k, Kind::Doc | Kind::Image | Kind::Video),
            };
            let mut v: Vec<(u32, u32)> = ix.entries.iter().enumerate().filter(|(_, e)| want(e.kind)).map(|(i, e)| (e.mtime, i as u32)).collect();
            let n = if f == Filter::All { 5 } else { 40 }.min(v.len());
            if n > 0 {
                v.select_nth_unstable_by(n - 1, |a, b| b.cmp(a));
                v.truncate(n);
                v.sort_unstable_by(|a, b| b.cmp(a));
            }
            out.push(Group { title: "Terakhir diubah", items: v.iter().map(|x| file_item(&ix, x.1, 0.0)).collect() });
        }
        if f == Filter::Web {
            let marks = read(&self.marks);
            out.push(Group { title: "Bookmark", items: marks.iter().take(60).map(|m| m.item(0.0)).collect() });
        }
        out.retain(|g| !g.items.is_empty());
        out
    }

    fn search(&self, seq: u64, q: &str, toks: &[String], f: Filter) -> Vec<Group> {
        let cfg = self.config();
        let all = f == Filter::All;
        let ql = q.trim().to_lowercase();
        let usage = self.usage.lock().unwrap_or_else(|e| e.into_inner());
        let mut direct: Vec<Item> = vec![];
        if all && let Some(a) = calc::eval(q) {
            direct.push(Item {
                id: "calc".into(),
                title: a.shown,
                sub: a.input,
                kind: Kind::Calc,
                action: Action::Copy(a.raw),
                icon: Icon::Glyph,
                score: 400.0,
                snippet: None,
                mtime: None,
            });
        }
        if all || f == Filter::Web {
            if let Some(u) = web::as_url(q) {
                direct.push(link(format!("Buka {}", q.trim()), "Di browser".into(), u, 300.0));
            } else if let Some((name, u, rest)) = web::site(&cfg, q) {
                direct.push(link(rest.into(), format!("Cari di {name}"), u, 300.0));
            }
        }
        let mut apps: Vec<Item> = vec![];
        let mut sys: Vec<Item> = vec![];
        if all || f == Filter::Apps {
            let list = read(&self.apps);
            apps = list
                .iter()
                .filter_map(|a| {
                    let s = a.score(toks);
                    (s > 0.0).then_some((s, a))
                })
                .map(|(s, a)| a.item(s * 100.0 + 12.0 + usage.boost(&format!("app:{}", a.id), &ql)))
                .collect();
            sort(&mut apps, if all { 5 } else { 60 });
        }
        if all {
            sys = commands(platform::autostart, &cfg.pintasan)
                .into_iter()
                .filter_map(|(mut it, keys)| {
                    let s = keys.split('|').map(|k| matcher::score_all(k, k, toks, false)).fold(0.0, f32::max);
                    it.score = s * 100.0 + 4.0 + usage.boost(&it.id, &ql);
                    // Perintah sistem butuh kecocokan yang jelas.
                    (s >= 0.8 && ql.chars().count() >= 3).then_some(it)
                })
                .collect();
            sort(&mut sys, 3);
        }
        let mut marks: Vec<Item> = vec![];
        if all || f == Filter::Web {
            marks = read(&self.marks)
                .iter()
                .filter_map(|m| {
                    let s = m.score(toks);
                    (s > 0.0).then(|| m.item(s * 100.0 - 6.0 + usage.boost(&format!("url:{}", m.url), &ql)))
                })
                .collect();
            sort(&mut marks, if all { 3 } else { 40 });
        }
        let ix = read(&self.files);
        // Hanya beberapa file yang pernah dibuka, jadi cukup dicek lewat nama path-nya.
        let used: std::collections::HashMap<&str, f32> =
            usage.top("file:").into_iter().take(200).map(|id| (&id[5..], usage.boost(id, &ql))).collect();
        let names: std::collections::HashSet<&str> = used.keys().filter_map(|p| Path::new(p).file_name()?.to_str()).collect();
        let boost = |e: &Entry| {
            if !names.contains(ix.name(e)) {
                return 0.0;
            }
            ix.path(e).to_str().and_then(|p| used.get(p).copied()).unwrap_or(0.0)
        };
        let stale = || self.stale(seq);
        let to_items = |v: Vec<(f32, u32)>| v.into_iter().map(|(s, i)| file_item(&ix, i, s)).collect::<Vec<_>>();
        let mut groups: Vec<Group> = vec![];
        let mut add = |title, items: Vec<Item>| groups.push(Group { title, items });
        match f {
            Filter::All => {
                let [d, fo, m, o] = ix.search(
                    toks,
                    [6, 4, 4, 4],
                    |k| match k {
                        Kind::Doc => Some(0),
                        Kind::Folder => Some(1),
                        Kind::Image | Kind::Video | Kind::Audio => Some(2),
                        _ => Some(3),
                    },
                    boost,
                    stale,
                );
                add("Aplikasi", apps);
                add("Perintah", sys);
                add("Dokumen", to_items(d));
                add("Folder", to_items(fo));
                add("Media", to_items(m));
                add("File lain", to_items(o));
                add("Bookmark", marks);
            }
            Filter::Apps => add("Aplikasi", apps),
            Filter::Web => add("Bookmark", marks),
            _ => {
                let [v] = ix.search(
                    toks,
                    [80],
                    |k| {
                        let ok = match f {
                            Filter::Docs => k == Kind::Doc,
                            Filter::Media => matches!(k, Kind::Image | Kind::Video | Kind::Audio),
                            _ => k == Kind::Folder,
                        };
                        ok.then_some(0)
                    },
                    boost,
                    stale,
                );
                add(f.label(), to_items(v));
            }
        }
        // Hasil teratas naik ke paling atas, apa pun jenisnya.
        if all {
            let best = groups.iter().enumerate().filter_map(|(i, g)| Some((i, g.items.first()?.score))).max_by(|a, b| a.1.total_cmp(&b.1));
            let mut top = direct;
            if top.is_empty()
                && let Some((i, s)) = best
                && s > 55.0
            {
                top.push(groups[i].items.remove(0));
            }
            groups.sort_by(|a, b| {
                let m = |g: &Group| g.items.first().map_or(f32::MIN, |i| i.score);
                m(b).total_cmp(&m(a))
            });
            groups.insert(0, Group { title: "Hasil teratas", items: top });
        } else if !direct.is_empty() {
            groups.insert(0, Group { title: "Langsung buka", items: direct });
        }
        if all || f == Filter::Web {
            let mut v = vec![link(q.trim().into(), format!("Cari di {}", cfg.nama_pencari), web::fill(&cfg.pencari, q), 0.0)];
            if f == Filter::Web {
                v.extend(
                    cfg.situs
                        .values()
                        .filter(|s| s.0 != cfg.nama_pencari)
                        .map(|(n, t)| link(q.trim().into(), format!("Cari di {n}"), web::fill(t, q), 0.0)),
                );
            }
            groups.push(Group { title: "Web", items: v });
        }
        groups.retain(|g| !g.items.is_empty());
        groups
    }

    fn inside(&self, seq: u64, q: &str, toks: &[String], make: &dyn Fn(Vec<Group>, bool) -> Results) {
        let phrase = matcher::lower_same_len(q.trim());
        if phrase.chars().count() < 3 {
            return self.publish(make(vec![], false));
        }
        // Tunggu jeda ketikan sebelum membaca banyak file.
        std::thread::sleep(Duration::from_millis(120));
        if self.stale(seq) {
            return;
        }
        let ix = read(&self.files);
        let mut c: Vec<u32> = (0..ix.len() as u32)
            .filter(|&i| {
                let e = &ix.entries[i as usize];
                matches!(e.kind, Kind::Doc | Kind::Code) && content::readable(ix.name(e))
            })
            .collect();
        // Dokumen dulu, lalu yang terbaru.
        c.sort_unstable_by_key(|&i| {
            let e = &ix.entries[i as usize];
            (e.kind != Kind::Doc, std::cmp::Reverse(e.mtime))
        });
        let mut found: Vec<Item> = vec![];
        let total = c.len();
        let mut done = 0;
        for part in c.chunks(64) {
            let hits: Vec<Item> = part
                .par_iter()
                .filter_map(|&i| {
                    if self.stale(seq) {
                        return None;
                    }
                    let e = &ix.entries[i as usize];
                    let (s, snip) = self.texts.get(&ix.path(e), e.mtime)?.find(&phrase, toks)?;
                    let mut it = file_item(&ix, i, s);
                    it.snippet = Some(snip);
                    Some(it)
                })
                .collect();
            if self.stale(seq) {
                return;
            }
            done += part.len();
            let fresh = !hits.is_empty();
            found.extend(hits);
            found.sort_by(|a, b| b.score.total_cmp(&a.score));
            if fresh || done % 512 == 0 {
                self.publish(make(group_inside(&found), done < total));
            }
            if found.len() >= 60 {
                break;
            }
        }
        self.publish(make(group_inside(&found), false));
    }
}

fn group_inside(v: &[Item]) -> Vec<Group> {
    if v.is_empty() { vec![] } else { vec![Group { title: "Ditemukan di dalam", items: v.to_vec() }] }
}

fn sort(v: &mut Vec<Item>, n: usize) {
    v.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.title.len().cmp(&b.title.len())).then_with(|| a.title.cmp(&b.title)));
    v.truncate(n);
}

fn link(title: String, sub: String, url: String, score: f32) -> Item {
    Item { id: format!("web:{sub}"), title, sub, kind: Kind::Web, action: Action::Url(url), icon: Icon::Glyph, score, snippet: None, mtime: None }
}

fn file_item(ix: &FileIndex, i: u32, score: f32) -> Item {
    let e = &ix.entries[i as usize];
    let path = ix.path(e);
    let name = ix.name(e).to_string();
    let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    let icon = if e.kind == Kind::Image && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "ico" | "tif" | "tiff") {
        Icon::Thumb(path.clone())
    } else if cfg!(windows) && matches!(ext.as_str(), "exe" | "lnk" | "msi") {
        Icon::Shell(path.to_string_lossy().into_owned())
    } else {
        Icon::Glyph
    };
    Item {
        id: format!("file:{}", path.display()),
        sub: tilde(Path::new(ix.dir(e))),
        title: name,
        kind: e.kind,
        action: Action::Open(path),
        icon,
        score,
        snippet: None,
        mtime: Some(e.mtime).filter(|m| *m > 0),
    }
}

fn commands(autostart: impl Fn() -> bool, key: &str) -> Vec<(Item, &'static str)> {
    let c = |title: &str, sub: &str, s: Sys, keys| {
        let it = Item {
            id: format!("sys:{s:?}"),
            title: title.into(),
            sub: sub.into(),
            kind: Kind::System,
            action: Action::Sys(s),
            icon: Icon::Glyph,
            score: 0.0,
            snippet: None,
            mtime: None,
        };
        (it, keys)
    };
    let auto = autostart();
    let mut v = vec![
        c("Kunci layar", "Komputer tetap menyala", Sys::Lock, "kunci layar|lock screen"),
        c("Tidurkan komputer", "Pekerjaan tetap tersimpan di memori", Sys::Sleep, "tidur|sleep|suspend"),
        c("Mulai ulang komputer", "Semua aplikasi akan ditutup", Sys::Restart, "mulai ulang komputer|restart|reboot"),
        c("Matikan komputer", "Semua aplikasi akan ditutup", Sys::Shutdown, "matikan komputer|shutdown|shut down|power off"),
        c("Keluar dari akun", "Semua aplikasi akan ditutup", Sys::Logout, "keluar dari akun|logout|log out|sign out"),
        c("Tema gelap", "Tampilan Kilat", Sys::Theme("gelap"), "tema gelap|dark mode"),
        c("Tema terang", "Tampilan Kilat", Sys::Theme("terang"), "tema terang|light mode"),
        c("Tema otomatis", "Ikut pengaturan sistem", Sys::Theme("otomatis"), "tema otomatis"),
        c("Pengaturan Kilat", "Buka config.toml", Sys::Settings, "pengaturan kilat|kilat settings|config"),
        c("Pindai ulang file", "Perbarui daftar file dan aplikasi", Sys::Reindex, "pindai ulang file|reindex|indeks ulang|kilat pindai"),
        c(
            if auto { "Jangan jalankan Kilat saat login" } else { "Jalankan Kilat saat login" },
            if auto { "Sekarang aktif" } else { "Sekarang tidak aktif" },
            Sys::Autostart,
            "jalankan kilat saat login|autostart|startup",
        ),
        c("Tutup Kilat sepenuhnya", "Pintasan papan ketik ikut berhenti", Sys::Quit, "tutup kilat sepenuhnya|keluar kilat|quit kilat"),
    ];
    if !cfg!(windows) {
        v.push(c(
            &format!("Pasang pintasan {key}"),
            "Lewat pengaturan keyboard sistem",
            Sys::Shortcut,
            "pasang pintasan|pasang shortcut|pintasan keyboard",
        ));
    }
    v
}
