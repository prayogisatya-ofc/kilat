//! Pencarian di dalam isi dokumen: teks, Word, Excel, PowerPoint, OpenDocument, PDF.

use crate::matcher;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAX_FILE: u64 = 24 << 20;
const MAX_TEXT: usize = 1 << 20;
const MAX_CACHE: usize = 96 << 20;

pub fn readable(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    is_text(&ext) || is_zip(&ext) || ext == "pdf"
}
fn is_text(e: &str) -> bool {
    matches!(
        e,
        "txt"
            | "md"
            | "markdown"
            | "csv"
            | "tsv"
            | "tex"
            | "org"
            | "log"
            | "rs"
            | "py"
            | "js"
            | "ts"
            | "tsx"
            | "jsx"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "cs"
            | "go"
            | "java"
            | "kt"
            | "php"
            | "rb"
            | "swift"
            | "dart"
            | "lua"
            | "sh"
            | "ps1"
            | "bat"
            | "sql"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "vue"
            | "svelte"
            | "json"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "ini"
            | "conf"
    )
}
fn is_zip(e: &str) -> bool {
    matches!(e, "docx" | "docm" | "xlsx" | "xlsm" | "pptx" | "pptm" | "odt" | "ods" | "odp" | "epub")
}

pub fn extract(p: &Path) -> Option<String> {
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    if std::fs::metadata(p).ok()?.len() > MAX_FILE {
        return None;
    }
    if ext == "pdf" {
        // Pustaka PDF bisa panik pada berkas yang cacat.
        let bytes = std::fs::read(p).ok()?;
        let t = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes).ok()).ok()??;
        return Some(cut(t));
    }
    if is_zip(&ext) {
        return zipped(p, &ext);
    }
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(MAX_TEXT as u64).read_to_end(&mut b).ok()?;
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let be = b[0] == 0xFE;
        let u: Vec<u16> =
            b[2..].as_chunks::<2>().0.iter().map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        return Some(String::from_utf16_lossy(&u));
    }
    if b[..b.len().min(1024)].contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&b).into_owned())
}

fn cut(mut t: String) -> String {
    if t.len() > MAX_TEXT {
        let mut n = MAX_TEXT;
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        t.truncate(n);
    }
    t
}

fn zipped(p: &Path, ext: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(p).ok()?)).ok()?;
    let want = |n: &str| match ext {
        "docx" | "docm" => n == "word/document.xml" || n.starts_with("word/footnotes"),
        "xlsx" | "xlsm" => n == "xl/sharedStrings.xml",
        "pptx" | "pptm" => n.starts_with("ppt/slides/slide") && n.ends_with(".xml"),
        "epub" => n.ends_with("html") || n.ends_with(".htm"),
        _ => n == "content.xml",
    };
    let mut names: Vec<String> = z.file_names().filter_map(|n| Some(n.ok()?.into_owned())).filter(|n| want(n)).collect();
    // slide2 sebelum slide10
    names.sort_by_key(|n| (n.len(), n.clone()));
    let mut out = String::new();
    for n in names {
        let mut xml = String::new();
        // Batasi hasil dekompresi, supaya berkas jebakan tidak menghabiskan memori.
        z.by_name(&n).ok()?.take(16 << 20).read_to_string(&mut xml).ok()?;
        strip_xml(&xml, &mut out);
        out.push('\n');
        if out.len() > MAX_TEXT {
            break;
        }
    }
    Some(cut(out))
}

fn strip_xml(x: &str, out: &mut String) {
    let mut rest = x;
    while let Some(i) = rest.find('<') {
        unescape(&rest[..i], out);
        let Some(j) = rest[i..].find('>') else { return };
        let tag = rest[i + 1..i + j].trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        let closing = rest[i + 1..].starts_with('/');
        match tag {
            "w:p" | "a:p" | "text:p" | "text:h" | "si" | "p" | "h1" | "h2" | "h3" | "li" | "div" if closing => out.push('\n'),
            "w:tab" | "w:br" | "text:tab" | "text:s" | "text:line-break" | "br" | "table:table-cell" => out.push(' '),
            _ => {}
        }
        rest = &rest[i + j + 1..];
    }
    unescape(rest, out);
}

fn unescape(s: &str, out: &mut String) {
    let mut r = s;
    while let Some(i) = r.find('&') {
        out.push_str(&r[..i]);
        r = &r[i..];
        let Some(j) = r.find(';').filter(|&j| j <= 10) else {
            out.push('&');
            r = &r[1..];
            continue;
        };
        let e = &r[1..j];
        let c = match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => e
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        out.extend(c);
        r = &r[j + 1..];
    }
    out.push_str(r);
}

/// Teks yang sudah dibaca, supaya ketikan berikutnya tidak membuka file lagi.
#[derive(Default)]
pub struct Cache {
    map: Mutex<(HashMap<PathBuf, (u32, Option<Arc<Text>>)>, usize)>,
}
pub struct Text {
    orig: String,
    low: String,
}

impl Cache {
    pub fn get(&self, p: &Path, mtime: u32) -> Option<Arc<Text>> {
        if let Ok(g) = self.map.lock()
            && let Some((m, t)) = g.0.get(p)
            && *m == mtime
        {
            return t.clone();
        }
        let t = extract(p).map(|orig| Arc::new(Text { low: matcher::lower_same_len(&orig), orig }));
        let size = t.as_ref().map_or(0, |t| t.orig.len() * 2) + 200;
        if let Ok(mut g) = self.map.lock() {
            if g.1 + size > MAX_CACHE {
                *g = Default::default();
            }
            g.1 += size;
            g.0.insert(p.into(), (mtime, t.clone()));
        }
        t
    }
}

impl Text {
    /// Semua kata harus ada; kutipan diambil di sekitar kecocokan terbaik.
    pub fn find(&self, phrase: &str, toks: &[String]) -> Option<(f32, String)> {
        let (at, score) = match memchr::memmem::find(self.low.as_bytes(), phrase.as_bytes()) {
            Some(i) => (i, 100.0),
            None if toks.len() > 1 => {
                let mut first = usize::MAX;
                for t in toks {
                    first = first.min(memchr::memmem::find(self.low.as_bytes(), t.as_bytes())?);
                }
                (first, 60.0)
            }
            None => return None,
        };
        let o = &self.orig;
        let ls = o[..at].rfind('\n').map_or(0, |i| i + 1);
        let mut s = ls.max(at.saturating_sub(48));
        while !o.is_char_boundary(s) {
            s += 1;
        }
        if s > ls {
            // Mulai dari awal kata.
            s += o[s..at].find(' ').map_or(0, |i| i + 1);
        }
        let mut e = o[at..].find('\n').map_or(o.len(), |i| at + i).min(at + 160);
        while !o.is_char_boundary(e) {
            e -= 1;
        }
        let body = o[s..e.max(s)].split_whitespace().collect::<Vec<_>>().join(" ");
        Some((score, if s > ls { format!("… {body}") } else { body }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn docx_dan_kutipan() {
        let p = std::env::temp_dir().join(format!("kilat-{}.docx", std::process::id()));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(
            b"<w:document><w:p><w:r><w:t>Perjanjian sewa</w:t></w:r></w:p><w:p><w:t>Harga R&amp;D &#233; lima juta rupiah</w:t></w:p></w:document>",
        )
        .unwrap();
        z.finish().unwrap();
        let c = Cache::default();
        let t = c.get(&p, 1).unwrap();
        assert_eq!(t.find("lima juta", &["lima".into(), "juta".into()]).unwrap().1, "Harga R&D é lima juta rupiah");
        assert!(t.find("sewa rupiah", &["sewa".into(), "rupiah".into()]).unwrap().0 < 100.0);
        assert!(t.find("mobil", &["mobil".into()]).is_none());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn kutipan_di_tengah_huruf_multibyte() {
        let orig = "é".repeat(200) + " target " + &"漢".repeat(200);
        let t = Text { low: matcher::lower_same_len(&orig), orig };
        assert!(t.find("target", &["target".into()]).unwrap().1.contains("target"));
    }

    #[test]
    fn pdf_rusak_tidak_menjatuhkan() {
        let p = std::env::temp_dir().join(format!("kilat-{}.pdf", std::process::id()));
        std::fs::write(&p, b"%PDF-1.4 bukan pdf").unwrap();
        assert!(extract(&p).is_none());
        std::fs::remove_file(p).unwrap();
    }
}
