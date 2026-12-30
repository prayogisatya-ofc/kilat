//! Riwayat pemakaian lokal: yang sering dan baru dibuka naik ke atas.

use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Default, Serialize, Deserialize)]
pub struct Usage {
    items: HashMap<String, (u32, u32)>,
    /// Kueri terakhir yang berujung ke item tertentu.
    picks: HashMap<String, String>,
}

fn path() -> PathBuf {
    crate::config::data_dir().join("riwayat.json")
}

impl Usage {
    pub fn load() -> Self {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn record(&mut self, id: &str, query: &str) {
        let e = self.items.entry(id.into()).or_insert((0, 0));
        *e = (e.0.saturating_add(1), crate::files::now_secs());
        let q = query.trim().to_lowercase();
        if !q.is_empty() && q.len() <= 40 {
            self.picks.insert(q, id.into());
        }
        if self.items.len() > 2000 {
            let mut v: Vec<_> = self.items.drain().collect();
            v.sort_by_key(|x| std::cmp::Reverse(x.1.1));
            v.truncate(1500);
            self.items = v.into_iter().collect();
            self.picks.retain(|_, id| self.items.contains_key(id));
        }
        let _ = std::fs::create_dir_all(crate::config::data_dir());
        if let Ok(b) = serde_json::to_vec(&self) {
            let tmp = path().with_extension("tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(tmp, path());
            }
        }
    }

    pub fn boost(&self, id: &str, query: &str) -> f32 {
        let Some(&(n, last)) = self.items.get(id) else { return 0.0 };
        let days = crate::files::now_secs().saturating_sub(last) as f32 / 86400.0;
        let freq = (6.0 * (1.0 + n as f32).ln()).min(18.0) / (1.0 + days / 30.0);
        freq + if self.picks.get(query).is_some_and(|x| x == id) { 25.0 } else { 0.0 }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn top(&self, prefix: &str) -> Vec<&str> {
        let mut v: Vec<_> = self.items.keys().filter(|k| k.starts_with(prefix)).map(|k| (self.boost(k, "\0"), k.as_str())).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        v.into_iter().map(|x| x.1).collect()
    }
}
