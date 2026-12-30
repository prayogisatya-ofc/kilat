//! Pemuat ikon dan gambar kecil di utas terpisah.

use crate::model::Icon;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Condvar, Mutex},
};

const PX: u32 = 96;

#[derive(Default)]
struct State {
    done: HashMap<Icon, Option<TextureHandle>>,
    // Tumpukan: yang terakhir diminta (yang sedang terlihat) dikerjakan dulu.
    todo: Vec<Icon>,
}

#[derive(Clone, Default)]
pub struct Icons(Arc<(Mutex<State>, Condvar)>);

impl Icons {
    pub fn start(ctx: &egui::Context) -> Icons {
        let me = Icons::default();
        for _ in 0..2 {
            let (s, ctx) = (me.0.clone(), ctx.clone());
            std::thread::spawn(move || {
                #[cfg(windows)]
                let _com = crate::platform::com_init();
                loop {
                    let icon = {
                        let Ok(mut g) = s.0.lock() else { return };
                        loop {
                            if let Some(i) = g.todo.pop() {
                                break i;
                            }
                            let Ok(n) = s.1.wait(g) else { return };
                            g = n;
                        }
                    };
                    let img = std::panic::catch_unwind(|| load(&icon)).ok().flatten();
                    let tex = img.map(|i| {
                        ctx.load_texture("ikon", i, TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR })
                    });
                    if let Ok(mut g) = s.0.lock() {
                        g.done.insert(icon, tex);
                    }
                    ctx.request_repaint();
                }
            });
        }
        me
    }

    /// `None` selagi dimuat atau bila tidak ada gambarnya.
    pub fn get(&self, icon: &Icon) -> Option<TextureHandle> {
        if *icon == Icon::Glyph {
            return None;
        }
        let mut g = self.0.0.lock().ok()?;
        if let Some(t) = g.done.get(icon) {
            return t.clone();
        }
        if g.done.len() > 600 {
            g.done.retain(|k, _| matches!(k, Icon::Named(_)));
        }
        // Tandai lebih dulu supaya tidak diminta dua kali.
        g.done.insert(icon.clone(), None);
        g.todo.push(icon.clone());
        self.0.1.notify_one();
        None
    }
}

fn load(i: &Icon) -> Option<ColorImage> {
    match i {
        Icon::Glyph => None,
        Icon::Thumb(p) => picture(p, PX),
        #[cfg(windows)]
        Icon::Shell(s) => crate::platform::shell_icon(s, PX as i32),
        #[cfg(not(windows))]
        Icon::Shell(_) => None,
        #[cfg(windows)]
        Icon::Named(_) => None,
        #[cfg(not(windows))]
        Icon::Named(n) => picture(&theme::find(n)?, PX),
    }
}

/// Muat gambar apa pun dan kecilkan sampai muat di `max`.
pub fn picture(p: &Path, max: u32) -> Option<ColorImage> {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "svg" || ext == "svgz" {
        return svg(&std::fs::read(p).ok()?, max);
    }
    let mut r = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(400 << 20);
    r.limits(lim);
    use image::ImageDecoder;
    let mut d = r.into_decoder().ok()?;
    let orient = d.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(d).ok()?;
    if img.width() > max || img.height() > max {
        img = img.thumbnail(max, max);
    }
    if let Some(o) = orient {
        img.apply_orientation(o);
    }
    let b = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([b.width() as usize, b.height() as usize], b.as_raw()))
}

fn svg(data: &[u8], max: u32) -> Option<ColorImage> {
    use resvg::{tiny_skia, usvg};
    let t = usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let s = t.size();
    let k = max as f32 / s.width().max(s.height());
    let (w, h) = ((s.width() * k).round().max(1.0) as u32, (s.height() * k).round().max(1.0) as u32);
    let mut pm = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&t, tiny_skia::Transform::from_scale(k, k), &mut pm.as_mut());
    Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], pm.data()))
}

#[cfg(not(windows))]
mod theme {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
        sync::OnceLock,
    };

    /// Nama ikon → (nilai, path). Dibangun sekali saja.
    static MAP: OnceLock<HashMap<String, (i32, PathBuf)>> = OnceLock::new();

    pub fn find(n: &str) -> Option<PathBuf> {
        if n.starts_with('/') {
            return Some(PathBuf::from(n)).filter(|p| p.exists());
        }
        let m = MAP.get_or_init(build);
        let stem = [".png", ".svg", ".xpm"].iter().find_map(|e| n.strip_suffix(e)).unwrap_or(n);
        m.get(stem).map(|x| x.1.clone())
    }

    fn current() -> Vec<String> {
        let mut v = vec![];
        if let Ok(o) = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]).output() {
            v.push(String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string());
        }
        if let Some(s) = dirs::config_dir().and_then(|c| std::fs::read_to_string(c.join("kdeglobals")).ok())
            && let Some(t) = s.split("[Icons]").nth(1).and_then(|s| s.lines().find_map(|l| l.strip_prefix("Theme=")))
        {
            let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
            v.insert(if kde { 0 } else { v.len() }, t.trim().to_string());
        }
        v
    }

    fn build() -> HashMap<String, (i32, PathBuf)> {
        let mut bases: Vec<PathBuf> = crate::apps::linux::data_dirs().iter().map(|d| d.join("icons")).collect();
        bases.extend(dirs::home_dir().map(|h| h.join(".icons")));
        // Urutan tema: pilihan pengguna, induknya, lalu tema umum.
        let mut themes = current();
        let mut i = 0;
        while i < themes.len() && themes.len() < 12 {
            for b in &bases {
                if let Ok(s) = std::fs::read_to_string(b.join(&themes[i]).join("index.theme")) {
                    let inh = s.lines().find_map(|l| l.strip_prefix("Inherits=")).unwrap_or("").to_string();
                    themes.extend(inh.split(',').map(|x| x.trim().to_string()));
                    break;
                }
            }
            i += 1;
        }
        themes.extend(["hicolor", "Adwaita", "breeze", "Yaru", "Papirus"].map(String::from));
        let mut seen = std::collections::HashSet::new();
        themes.retain(|t| !t.is_empty() && seen.insert(t.clone()));
        let mut map = HashMap::new();
        for (ti, t) in themes.iter().enumerate() {
            for b in &bases {
                scan(&b.join(t), -(ti as i32) * 1000, 0, &mut map);
            }
        }
        for d in crate::apps::linux::data_dirs() {
            files(&d.join("pixmaps"), -50_000, &mut map);
        }
        map
    }

    fn scan(dir: &Path, base: i32, depth: u8, map: &mut HashMap<String, (i32, PathBuf)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let n = e.file_name().to_string_lossy().to_string();
            if n == "apps" || n == "legacy" || n == "categories" || n == "preferences" || n == "places" || n == "mimetypes" {
                let rel = p.strip_prefix(dir.ancestors().nth(depth as usize).unwrap_or(dir)).unwrap_or(&p).to_string_lossy().to_string();
                let penalty = if n == "apps" { 0 } else { 60 };
                files(&p, base + size_score(&rel) - penalty, map);
                // Sebagian tema menaruh ukuran di bawah kategori: apps/64
                for s in std::fs::read_dir(&p).into_iter().flatten().flatten().filter(|s| s.path().is_dir()) {
                    files(&s.path(), base + size_score(&s.file_name().to_string_lossy()) - penalty, map);
                }
            } else if depth < 1 {
                scan(&p, base, depth + 1, map);
            }
        }
    }

    fn size_score(rel: &str) -> i32 {
        if rel.contains("symbolic") {
            return -500;
        }
        if rel.contains("scalable") {
            return 400;
        }
        let n: i32 = rel.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(32);
        if n >= 64 { 390 - (n - 96).abs() / 4 } else { n }
    }

    fn files(dir: &Path, score: i32, map: &mut HashMap<String, (i32, PathBuf)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let n = e.file_name();
            let Some((stem, ext)) = n.to_str().and_then(|n| n.rsplit_once('.')) else { continue };
            if ext != "png" && ext != "svg" {
                continue;
            }
            if map.get(stem).is_none_or(|x| x.0 < score) {
                map.insert(stem.to_string(), (score, e.path()));
            }
        }
    }
}
