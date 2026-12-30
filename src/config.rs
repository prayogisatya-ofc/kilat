use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

/// Windows memesan Win+Space untuk ganti bahasa dan tidak mengizinkan aplikasi memakainya.
pub const DEFAULT_KEY: &str = if cfg!(windows) { "Alt+Space" } else { "Win+Space" };

const TEMPLATE: &str = r##"# Pengaturan Kilat. Simpan file ini, lalu buka Kilat lagi; perubahan langsung terbaca.
# Khusus `pintasan`: keluar dari Kilat dulu, lalu jalankan lagi.

# Tombol untuk memunculkan Kilat, misalnya "Alt+Space", "Ctrl+Space", "Win+K".
pintasan = "{TOMBOL}"

# "otomatis" ikut sistem, atau "gelap" / "terang".
tema = "otomatis"

# Warna langit di bagian atas: "otomatis" ikut jam, atau pagi / siang / sore / malam.
langit = "otomatis"

# Matikan kalau lebih suka tanpa gerakan.
animasi = true

# Ubah ke false kalau sekeliling jendela tampak hitam (sebagian GPU lama). Berlaku setelah Kilat dijalankan ulang.
transparan = true

# Tutup Kilat saat klik di luar jendelanya.
tutup_saat_pindah = true

# Folder yang dicari. Kosong berarti folder pengguna, ditambah drive lain di Windows.
# Contoh Linux:   folder = ["~", "/mnt/data"]
# Contoh Windows: folder = ['C:\Users\saya', 'D:\']
folder = []

# Nama folder yang dilewati, di samping daftar bawaan (node_modules, .git, target, dan lain-lain).
abaikan = []

# Ikutkan file dan folder tersembunyi.
tersembunyi = false

# Mesin pencari utama. {q} diganti dengan kata yang diketik.
pencari = "https://www.google.com/search?q={q}"
nama_pencari = "Google"

# Awalan untuk mencari langsung di situs tertentu: ketik "yt lofi" lalu Enter.
[situs]
g = ["Google", "https://www.google.com/search?q={q}"]
yt = ["YouTube", "https://www.youtube.com/results?search_query={q}"]
gh = ["GitHub", "https://github.com/search?q={q}&type=repositories"]
w = ["Wikipedia", "https://id.wikipedia.org/w/index.php?search={q}"]
maps = ["Google Maps", "https://www.google.com/maps/search/{q}"]
tr = ["Google Terjemahan", "https://translate.google.com/?sl=auto&tl=id&text={q}&op=translate"]
ddg = ["DuckDuckGo", "https://duckduckgo.com/?q={q}"]
tokped = ["Tokopedia", "https://www.tokopedia.com/search?q={q}"]
"##;

pub fn default_toml() -> String {
    TEMPLATE.replace("{TOMBOL}", DEFAULT_KEY)
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub pintasan: String,
    pub tema: String,
    pub langit: String,
    pub animasi: bool,
    pub transparan: bool,
    pub tutup_saat_pindah: bool,
    pub folder: Vec<String>,
    pub abaikan: Vec<String>,
    pub tersembunyi: bool,
    pub pencari: String,
    pub nama_pencari: String,
    pub situs: BTreeMap<String, (String, String)>,
}

impl Default for Config {
    fn default() -> Self {
        // `situs` kosong di sini; file bawaan yang mengisinya.
        Config {
            pintasan: DEFAULT_KEY.into(),
            tema: "otomatis".into(),
            langit: "otomatis".into(),
            animasi: true,
            transparan: true,
            tutup_saat_pindah: true,
            folder: vec![],
            abaikan: vec![],
            tersembunyi: false,
            pencari: "https://www.google.com/search?q={q}".into(),
            nama_pencari: "Google".into(),
            situs: BTreeMap::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("KILAT_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::config_dir().unwrap_or_default().join("kilat"))
}
pub fn data_dir() -> PathBuf {
    std::env::var_os("KILAT_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_default().join("kilat"))
}
pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Kembalikan pengaturan, dan pesan kalau filenya tidak bisa dibaca.
pub fn load() -> (Config, Option<String>) {
    let p = config_path();
    let default = || toml::from_str(&default_toml()).unwrap_or_default();
    match std::fs::read_to_string(&p) {
        Ok(s) => match toml::from_str(s.trim_start_matches('\u{feff}')) {
            Ok(c) => (c, None),
            Err(e) => {
                let line = e.span().map_or(1, |r| s[..r.start.min(s.len())].lines().count().max(1));
                (default(), Some(format!("config.toml baris {line} tidak terbaca. Sementara ini memakai pengaturan bawaan.")))
            }
        },
        Err(_) => {
            let _ = std::fs::create_dir_all(config_dir());
            let _ = std::fs::write(&p, default_toml());
            (default(), None)
        }
    }
}

/// Ubah satu nilai tanpa mengusik komentar pengguna.
pub fn set_str(key: &str, val: &str) -> std::io::Result<()> {
    let p = config_path();
    let s = std::fs::read_to_string(&p).unwrap_or_else(|_| default_toml());
    std::fs::write(p, with_value(&s, key, val))
}

fn with_value(s: &str, key: &str, val: &str) -> String {
    let new = format!("{key} = \"{val}\"");
    let is_key = |l: &str| l.trim_start().strip_prefix(key).is_some_and(|r| r.trim_start().starts_with('='));
    let table = s.lines().position(|l| l.trim_start().starts_with('[')).unwrap_or(usize::MAX);
    let mut out: Vec<String> = s.lines().map(String::from).collect();
    match out.iter().take(table).position(|l| is_key(l)) {
        Some(i) => out[i] = new,
        None => out.insert(0, new),
    }
    out.join("\n") + "\n"
}

pub fn expand(p: &str) -> PathBuf {
    match p.strip_prefix('~') {
        Some(r) => dirs::home_dir().unwrap_or_default().join(r.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bawaan_terbaca() {
        let c: Config = toml::from_str(&default_toml()).unwrap();
        assert_eq!(c.situs["yt"].0, "YouTube");
        assert_eq!(c.pintasan, Config::default().pintasan);
    }
    #[test]
    fn ubah_tema_menjaga_komentar() {
        let s = with_value(&default_toml(), "tema", "gelap");
        let c: Config = toml::from_str(&s).unwrap();
        assert_eq!(c.tema, "gelap");
        assert_eq!(s.lines().count(), default_toml().lines().count());
        let c: Config = toml::from_str(&with_value("[situs]\n", "tema", "terang")).unwrap();
        assert_eq!(c.tema, "terang");
    }
}
