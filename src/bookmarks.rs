//! Bookmark dari Chrome dan turunannya, serta Firefox.

use crate::{matcher, model::*, web};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub struct Mark {
    pub title: String,
    low: String,
    host: String,
    pub url: String,
}

impl Mark {
    fn new(title: &str, url: &str) -> Option<Mark> {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return None;
        }
        let host = web::host(url).to_lowercase();
        let title = if title.trim().is_empty() { host.clone() } else { title.trim().to_string() };
        Some(Mark { low: matcher::lower_same_len(&title), title, host, url: url.into() })
    }
    pub fn score(&self, t: &[String]) -> f32 {
        matcher::score_all(&self.title, &self.low, t, false).max(matcher::score_all(&self.host, &self.host, t, false) * 0.9)
    }
    pub fn item(&self, score: f32) -> Item {
        Item {
            id: format!("url:{}", self.url),
            title: self.title.clone(),
            sub: self.host.clone(),
            kind: Kind::Bookmark,
            action: Action::Url(self.url.clone()),
            icon: Icon::Glyph,
            score,
            snippet: None,
            mtime: None,
        }
    }
}

pub fn scan() -> Vec<Mark> {
    let mut chrome: Vec<PathBuf> = vec![];
    let mut firefox: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        if let Some(l) = dirs::data_local_dir() {
            chrome.extend(
                ["Google/Chrome", "Microsoft/Edge", "BraveSoftware/Brave-Browser", "Vivaldi", "Chromium"].map(|p| l.join(p).join("User Data")),
            );
        }
        if let Some(r) = dirs::config_dir() {
            chrome.push(r.join("Opera Software/Opera Stable"));
            firefox.push(r.join("Mozilla/Firefox/Profiles"));
        }
    } else if let Some(h) = dirs::home_dir() {
        let names = ["google-chrome", "chromium", "BraveSoftware/Brave-Browser", "microsoft-edge", "vivaldi", "opera"];
        chrome.extend(names.map(|p| h.join(".config").join(p)));
        chrome.push(h.join("snap/chromium/common/chromium"));
        for (id, p) in [
            ("com.google.Chrome", "google-chrome"),
            ("org.chromium.Chromium", "chromium"),
            ("com.brave.Browser", "BraveSoftware/Brave-Browser"),
            ("com.microsoft.Edge", "microsoft-edge"),
        ] {
            chrome.push(h.join(".var/app").join(id).join("config").join(p));
        }
        firefox.extend(
            [
                ".mozilla/firefox",
                ".config/mozilla/firefox",
                "snap/firefox/common/.mozilla/firefox",
                ".var/app/org.mozilla.firefox/.mozilla/firefox",
                ".zen",
            ]
            .map(|p| h.join(p)),
        );
    }
    let mut out = vec![];
    for root in chrome {
        chromium(&root.join("Bookmarks"), &mut out);
        for d in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            chromium(&d.path().join("Bookmarks"), &mut out);
        }
    }
    for root in firefox {
        for d in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let _ = mozilla(&d.path().join("places.sqlite"), &mut out);
        }
    }
    let mut seen = HashSet::new();
    out.retain(|m| seen.insert(m.url.clone()));
    out
}

fn chromium(p: &Path, out: &mut Vec<Mark>) {
    fn rec(v: &serde_json::Value, out: &mut Vec<Mark>) {
        if let Some(u) = v["url"].as_str() {
            out.extend(Mark::new(v["name"].as_str().unwrap_or(""), u));
        }
        for c in v["children"].as_array().into_iter().flatten() {
            rec(c, out);
        }
    }
    let Some(j) = std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return };
    for r in j["roots"].as_object().into_iter().flat_map(|o| o.values()) {
        rec(r, out);
    }
}

fn mozilla(p: &Path, out: &mut Vec<Mark>) -> Option<()> {
    if !p.exists() {
        return None;
    }
    // Firefox mengunci berkas aslinya, jadi yang dibaca salinannya.
    let dir = crate::config::data_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join("places-salinan.sqlite");
    let wal = dir.join("places-salinan.sqlite-wal");
    std::fs::copy(p, &tmp).ok()?;
    let _ = std::fs::remove_file(&wal);
    let _ = std::fs::copy(p.with_file_name("places.sqlite-wal"), &wal);
    let r = (|| -> rusqlite::Result<()> {
        let c = rusqlite::Connection::open(&tmp)?;
        let mut q =
            c.prepare("SELECT COALESCE(b.title, p.title, ''), p.url FROM moz_bookmarks b JOIN moz_places p ON p.id = b.fk WHERE b.type = 1")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for (t, u) in rows.flatten() {
            out.extend(Mark::new(&t, &u));
        }
        Ok(())
    })();
    for f in [tmp, wal, dir.join("places-salinan.sqlite-shm")] {
        let _ = std::fs::remove_file(f);
    }
    r.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn baca_keduanya() {
        let d = std::env::temp_dir().join(format!("kilat-bm-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("Bookmarks"),
            r#"{"roots":{"bar":{"children":[{"name":"Kompas","url":"https://www.kompas.com/x"},{"children":[{"name":"","url":"https://detik.com"},{"name":"js","url":"javascript:1"}]}]}}}"#,
        )
        .unwrap();
        let mut v = vec![];
        chromium(&d.join("Bookmarks"), &mut v);
        assert_eq!(v.iter().map(|m| m.title.as_str()).collect::<Vec<_>>(), ["Kompas", "detik.com"]);
        let c = rusqlite::Connection::open(d.join("places.sqlite")).unwrap();
        c.execute_batch("CREATE TABLE moz_places(id INTEGER, url TEXT, title TEXT); CREATE TABLE moz_bookmarks(type INTEGER, fk INTEGER, title TEXT); INSERT INTO moz_places VALUES(1,'https://rust-lang.org/','Rust'); INSERT INTO moz_bookmarks VALUES(1,1,NULL),(2,NULL,'folder');").unwrap();
        drop(c);
        let mut v = vec![];
        mozilla(&d.join("places.sqlite"), &mut v).unwrap();
        assert_eq!(v[0].title, "Rust");
        assert!(v[0].score(&["rust-lang".into()]) > 0.5);
        std::fs::remove_dir_all(d).unwrap();
    }
}
