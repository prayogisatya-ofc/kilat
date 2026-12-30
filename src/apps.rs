use crate::{matcher, model::*};

#[derive(Clone, Debug)]
pub struct App {
    pub id: String,
    pub name: String,
    pub low: String,
    /// Nama generik, kata kunci, dan nama program, untuk pencocokan cadangan.
    pub keywords: Vec<String>,
    pub comment: String,
    pub icon: Icon,
    pub launch: Launch,
}

impl App {
    pub fn score(&self, toks: &[String]) -> f32 {
        let s = matcher::score_all(&self.name, &self.low, toks, true);
        self.keywords.iter().map(|k| matcher::score_all(k, k, toks, false) * 0.75).fold(s, f32::max)
    }
    pub fn item(&self, score: f32) -> Item {
        Item {
            id: format!("app:{}", self.id),
            title: self.name.clone(),
            sub: self.comment.clone(),
            kind: Kind::App,
            action: Action::Launch(self.launch.clone()),
            icon: self.icon.clone(),
            score,
            snippet: None,
            mtime: None,
        }
    }
}

#[cfg(not(windows))]
pub use linux::scan;
#[cfg(windows)]
pub use win::scan;

#[cfg(not(windows))]
pub mod linux {
    use super::*;
    use std::{
        collections::{HashMap, HashSet},
        path::{Path, PathBuf},
    };

    pub fn data_dirs() -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = dirs::data_dir().into_iter().collect();
        if let Some(h) = dirs::home_dir() {
            v.push(h.join(".local/share/flatpak/exports/share"));
        }
        let sys = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or("/usr/local/share:/usr/share".into());
        v.extend(sys.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
        v.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop", "/usr/local/share", "/usr/share"].map(PathBuf::from));
        let mut seen = HashSet::new();
        v.retain(|p| seen.insert(p.clone()));
        v
    }

    pub fn scan() -> Vec<App> {
        let mut seen = HashSet::new();
        let mut out = vec![];
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
        for d in data_dirs() {
            collect(&d.join("applications"), "", &locale, &mut seen, &mut out, 0);
        }
        // Satu aplikasi bisa terpasang dari dua sumber dengan nama sama; tampilkan sekali.
        let mut names = HashSet::new();
        out.retain(|a: &App| names.insert((a.low.clone(), a.launch_key())));
        out.sort_by(|a, b| a.low.cmp(&b.low));
        out
    }

    impl App {
        fn launch_key(&self) -> String {
            match &self.launch {
                Launch::Exec { argv, .. } => argv.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default(),
                _ => String::new(),
            }
        }
    }

    fn collect(dir: &Path, prefix: &str, locale: &str, seen: &mut HashSet<String>, out: &mut Vec<App>, depth: u8) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let (p, n) = (e.path(), e.file_name());
            let Some(n) = n.to_str() else { continue };
            if p.is_dir() {
                if depth < 4 {
                    collect(&p, &format!("{prefix}{n}-"), locale, seen, out, depth + 1);
                }
            } else if let Some(stem) = n.strip_suffix(".desktop") {
                let id = format!("{prefix}{stem}");
                // Mencari Kilat di dalam Kilat tidak ada gunanya.
                if id == "kilat" {
                    continue;
                }
                // Versi pengguna menimpa versi sistem, termasuk bila disembunyikan.
                if !seen.insert(id.clone()) {
                    continue;
                }
                if let Some(a) = std::fs::read_to_string(&p).ok().and_then(|s| parse(&s, &id, &p, locale)) {
                    out.push(a);
                }
            }
        }
    }

    pub fn parse(s: &str, id: &str, file: &Path, locale: &str) -> Option<App> {
        let mut kv: HashMap<&str, &str> = HashMap::new();
        let mut inside = false;
        for l in s.lines() {
            let l = l.trim();
            if l.starts_with('[') {
                if inside {
                    break;
                }
                inside = l == "[Desktop Entry]";
            } else if inside
                && !l.starts_with('#')
                && let Some((k, v)) = l.split_once('=')
            {
                kv.entry(k.trim()).or_insert(v.trim());
            }
        }
        let yes = |k: &str| kv.get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
        if kv.get("Type").is_some_and(|t| *t != "Application") || yes("NoDisplay") || yes("Hidden") {
            return None;
        }
        let desktops: Vec<String> = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').map(String::from).collect();
        let listed = |k: &str| kv.get(k).map(|v| v.split(';').any(|d| desktops.iter().any(|x| x == d)));
        if !desktops[0].is_empty() && (listed("OnlyShowIn") == Some(false) || listed("NotShowIn") == Some(true)) {
            return None;
        }
        if let Some(t) = kv.get("TryExec")
            && !in_path(t)
        {
            return None;
        }
        let lang = locale.split(['.', '@']).next().unwrap_or("");
        let short = lang.split('_').next().unwrap_or("");
        let loc = |k: &str| -> Option<String> {
            kv.get(format!("{k}[{lang}]").as_str())
                .or_else(|| kv.get(format!("{k}[{short}]").as_str()))
                .or_else(|| kv.get(k))
                .map(|v| unescape(v))
                .filter(|v| !v.is_empty())
        };
        let name = loc("Name")?;
        let icon = kv.get("Icon").map(|i| i.to_string()).filter(|i| !i.is_empty());
        let argv = argv(&unescape(kv.get("Exec")?), &name, icon.as_deref(), file)?;
        let mut keywords: Vec<String> = vec![];
        let mut add = |s: &str| {
            let l = matcher::lower_same_len(s.trim());
            if !l.is_empty() && !keywords.contains(&l) {
                keywords.push(l);
            }
        };
        for k in ["GenericName", "Name"] {
            kv.get(k).into_iter().for_each(|v| add(v));
            loc(k).iter().for_each(|v| add(v));
        }
        kv.get("Keywords").into_iter().for_each(|v| v.split(';').for_each(&mut add));
        loc("Keywords").iter().for_each(|v| v.split(';').for_each(&mut add));
        let prog = argv[0].rsplit('/').next().unwrap_or("");
        if !["env", "sh", "bash", "flatpak", "snap", "python3", "gjs", "java"].contains(&prog) {
            add(prog);
        }
        let low = matcher::lower_same_len(&name);
        keywords.retain(|k| *k != low);
        Some(App {
            id: id.into(),
            low,
            keywords,
            comment: loc("GenericName").or_else(|| loc("Comment")).unwrap_or_default(),
            icon: icon.map_or(Icon::Glyph, Icon::Named),
            launch: Launch::Exec { argv, dir: kv.get("Path").filter(|p| !p.is_empty()).map(PathBuf::from), terminal: yes("Terminal") },
            name,
        })
    }

    pub fn in_path(p: &str) -> bool {
        if p.contains('/') {
            return Path::new(p).exists();
        }
        std::env::var_os("PATH").is_some_and(|v| std::env::split_paths(&v).any(|d| d.join(p).is_file()))
    }

    fn unescape(s: &str) -> String {
        let mut o = String::new();
        let mut it = s.chars();
        while let Some(c) = it.next() {
            if c != '\\' {
                o.push(c);
                continue;
            }
            match it.next() {
                Some('s') => o.push(' '),
                Some('n') => o.push('\n'),
                Some('t') => o.push('\t'),
                Some('r') => o.push('\r'),
                Some('\\') => o.push('\\'),
                Some(x) => {
                    o.push('\\');
                    o.push(x);
                }
                None => o.push('\\'),
            }
        }
        o
    }

    /// Pecah baris Exec sesuai spesifikasi, tanpa shell.
    fn argv(exec: &str, name: &str, icon: Option<&str>, file: &Path) -> Option<Vec<String>> {
        let mut out: Vec<String> = vec![];
        let mut cur = String::new();
        let (mut has, mut quoted) = (false, false);
        let mut it = exec.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '"' => {
                    quoted = !quoted;
                    has = true;
                }
                '\\' if quoted => cur.extend(it.next()),
                ' ' | '\t' if !quoted => {
                    if has {
                        out.push(std::mem::take(&mut cur));
                        has = false;
                    }
                }
                '%' if !quoted => match it.next() {
                    Some('%') => {
                        cur.push('%');
                        has = true;
                    }
                    Some('c') => {
                        cur += name;
                        has = true;
                    }
                    Some('k') => {
                        cur += &file.to_string_lossy();
                        has = true;
                    }
                    Some('i') => {
                        if let Some(i) = icon {
                            out.extend(["--icon".into(), i.into()]);
                        }
                    }
                    _ => {}
                },
                _ => {
                    cur.push(c);
                    has = true;
                }
            }
        }
        if has {
            out.push(cur);
        }
        (!quoted && out.first().is_some_and(|a| !a.is_empty())).then_some(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn p(s: &str) -> Option<App> {
            parse(s, "x", Path::new("/a/x.desktop"), "id_ID.UTF-8")
        }
        #[test]
        fn desktop() {
            let a = p("[Desktop Entry]\nType=Application\nName=Files\nName[id]=Berkas\nExec=\"/opt/my app/run\" --x=%% %U --name \"a \\\\\"b\"\nIcon=files\nKeywords=folder;manager;\n[Desktop Action new]\nName=Baru\nExec=salah").unwrap();
            assert_eq!(a.name, "Berkas");
            let Launch::Exec { argv, .. } = &a.launch else { panic!() };
            assert_eq!(argv, &["/opt/my app/run", "--x=%", "--name", "a \"b"]);
            assert!(a.score(&["files".into()]) > 0.5);
            assert!(a.score(&["folder".into()]) > 0.5);
            assert!(p("[Desktop Entry]\nName=A\nExec=a\nNoDisplay=true").is_none());
            assert!(p("[Desktop Entry]\nName=A\nExec=a\nTryExec=/tidak/ada").is_none());
            assert!(p("[Desktop Entry]\nName=A").is_none());
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        collections::HashSet,
        path::{Path, PathBuf},
    };
    use windows::Win32::{System::Com::*, UI::Shell::*};

    pub fn scan() -> Vec<App> {
        let mut out: Vec<App> = vec![];
        let mut seen = HashSet::new();
        for var in ["APPDATA", "ProgramData"] {
            if let Some(b) = std::env::var_os(var) {
                shortcuts(&PathBuf::from(b).join(r"Microsoft\Windows\Start Menu\Programs"), &mut seen, &mut out, 0);
            }
        }
        // AppsFolder memuat aplikasi Microsoft Store juga.
        for (name, aumid) in store().unwrap_or_default() {
            let low = matcher::lower_same_len(&name);
            if noise(&low) || !seen.insert(low.clone()) {
                continue;
            }
            out.push(App {
                id: aumid.clone(),
                name,
                low,
                keywords: vec![],
                comment: String::new(),
                icon: Icon::Shell(format!("shell:AppsFolder\\{aumid}")),
                launch: Launch::Store(aumid),
            });
        }
        out.sort_by(|a, b| a.low.cmp(&b.low));
        out
    }

    /// Pintasan "Uninstall" dan sejenisnya hanya mengganggu, dan berbahaya kalau tertekan Enter.
    fn noise(low: &str) -> bool {
        ["uninstall", "hapus instalasi", "readme", "release notes"].iter().any(|n| low.contains(n))
    }

    fn shortcuts(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<App>, depth: u8) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 6 {
                    shortcuts(&p, seen, out, depth + 1);
                }
                continue;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let (Some(name), Some(ps)) = (p.file_stem().and_then(|s| s.to_str()), p.to_str()) else { continue };
            if !["lnk", "url", "appref-ms"].contains(&ext.as_str()) {
                continue;
            }
            let low = matcher::lower_same_len(name);
            if noise(&low) || !seen.insert(low.clone()) {
                continue;
            }
            let folder = if depth > 0 { dir.file_name().and_then(|f| f.to_str()).unwrap_or("").to_string() } else { String::new() };
            out.push(App {
                id: low.clone(),
                name: name.into(),
                keywords: if folder.is_empty() { vec![] } else { vec![matcher::lower_same_len(&folder)] },
                comment: if folder.eq_ignore_ascii_case(name) { String::new() } else { folder },
                low,
                icon: Icon::Shell(ps.into()),
                launch: Launch::Path(p),
            });
        }
    }

    fn store() -> windows::core::Result<Vec<(String, String)>> {
        let mut v = vec![];
        unsafe {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let en: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
            loop {
                let mut one = [None];
                let mut got = 0u32;
                if en.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                let Some(it) = one[0].take() else { break };
                if let (Ok(n), Ok(a)) = (text(&it, SIGDN_NORMALDISPLAY), text(&it, SIGDN_PARENTRELATIVEPARSING)) {
                    v.push((n, a));
                }
            }
        }
        Ok(v)
    }

    unsafe fn text(i: &IShellItem, k: SIGDN) -> windows::core::Result<String> {
        unsafe {
            let p = i.GetDisplayName(k)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            Ok(s)
        }
    }
}
