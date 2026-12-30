use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Kind {
    App,
    System,
    Calc,
    Web,
    Bookmark,
    Folder,
    Doc,
    Image,
    Audio,
    Video,
    Archive,
    Code,
    Other,
}

impl Kind {
    pub fn from_name(name: &str) -> Kind {
        let ext = name.rsplit_once('.').filter(|(a, _)| !a.is_empty()).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "pdf" | "doc" | "docx" | "docm" | "odt" | "rtf" | "txt" | "md" | "markdown" | "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "tsv" | "ppt"
            | "pptx" | "pptm" | "odp" | "epub" | "mobi" | "tex" | "pages" | "numbers" | "djvu" | "org" | "one" => Kind::Doc,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "ico" | "tif" | "tiff" | "heic" | "avif" | "psd" | "ai" | "xcf" | "kra"
            | "raw" | "cr2" | "nef" | "arw" | "dng" | "fig" => Kind::Image,
            "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "wma" | "mid" => Kind::Audio,
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "flv" | "m4v" | "3gp" => Kind::Video,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "zst" | "bz2" | "tgz" | "iso" | "jar" => Kind::Archive,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "go" | "java" | "kt" | "php" | "rb" | "swift"
            | "dart" | "lua" | "sh" | "bash" | "ps1" | "bat" | "cmd" | "sql" | "html" | "htm" | "css" | "scss" | "vue" | "svelte" | "json"
            | "yaml" | "yml" | "toml" | "xml" | "ini" | "conf" | "ipynb" | "r" | "blade" | "log" | "zig" => Kind::Code,
            _ => Kind::Other,
        }
    }
    pub fn is_file(self) -> bool {
        matches!(self, Kind::Doc | Kind::Image | Kind::Audio | Kind::Video | Kind::Archive | Kind::Code | Kind::Other | Kind::Folder)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Apps,
    Docs,
    Media,
    Folders,
    Inside,
    Web,
}

impl Filter {
    pub const ALL: [Filter; 7] = [Filter::All, Filter::Apps, Filter::Docs, Filter::Media, Filter::Folders, Filter::Inside, Filter::Web];
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "Semua",
            Filter::Apps => "Aplikasi",
            Filter::Docs => "Dokumen",
            Filter::Media => "Media",
            Filter::Folders => "Folder",
            Filter::Inside => "Isi dokumen",
            Filter::Web => "Web",
        }
    }
    pub fn step(self, d: i32) -> Filter {
        let i = Self::ALL.iter().position(|f| *f == self).unwrap_or(0) as i32;
        Self::ALL[(i + d).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Launch {
    /// Perintah dari file .desktop
    #[cfg_attr(windows, allow(dead_code))]
    Exec { argv: Vec<String>, dir: Option<PathBuf>, terminal: bool },
    /// Pintasan .lnk di Start Menu
    #[cfg_attr(not(windows), allow(dead_code))]
    Path(PathBuf),
    /// Aplikasi Microsoft Store
    #[cfg_attr(not(windows), allow(dead_code))]
    Store(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sys {
    Lock,
    Sleep,
    Restart,
    Shutdown,
    Logout,
    Theme(&'static str),
    Settings,
    Reindex,
    Autostart,
    Shortcut,
    Quit,
}

impl Sys {
    /// Perintah yang memutus pekerjaan minta Enter dua kali.
    pub fn needs_confirm(self) -> bool {
        matches!(self, Sys::Restart | Sys::Shutdown | Sys::Logout)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open(PathBuf),
    Launch(Launch),
    Url(String),
    Copy(String),
    Sys(Sys),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// Nama ikon atau path dari file .desktop
    #[cfg_attr(windows, allow(dead_code))]
    Named(String),
    /// Ikon dari sistem untuk path (Windows)
    #[cfg_attr(not(windows), allow(dead_code))]
    Shell(String),
    /// Gambar kecil dari file itu sendiri
    Thumb(PathBuf),
    /// Glif bawaan sesuai jenis
    Glyph,
}

#[derive(Clone, Debug)]
pub struct Item {
    /// Kunci tetap untuk riwayat pemakaian.
    pub id: String,
    pub title: String,
    pub sub: String,
    pub kind: Kind,
    pub action: Action,
    pub icon: Icon,
    pub score: f32,
    /// Waktu ubah (detik Unix), ditampilkan di daftar file terbaru.
    pub mtime: Option<u32>,
    /// Kutipan isi file untuk filter "Isi dokumen".
    pub snippet: Option<String>,
}

impl Item {
    pub fn path(&self) -> Option<&std::path::Path> {
        match &self.action {
            Action::Open(p) => Some(p),
            _ => None,
        }
    }
}

pub struct Group {
    pub title: &'static str,
    pub items: Vec<Item>,
}
