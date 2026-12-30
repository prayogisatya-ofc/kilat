//! Isi panel kanan: gambar, teks awal, dan keterangan file.

use crate::{content, icons, model::*};
use chrono::{DateTime, Datelike, Local, Timelike};
use eframe::egui::{self, TextureHandle, TextureOptions};
use std::{
    path::Path,
    sync::{Arc, Condvar, Mutex},
};

#[derive(Default, Clone)]
pub struct Info {
    pub image: Option<TextureHandle>,
    pub text: Option<String>,
    pub facts: Vec<(&'static str, String)>,
    pub missing: bool,
}

type Slot = (Option<Item>, Option<(String, Info)>);

#[derive(Clone)]
pub struct Preview(Arc<(Mutex<Slot>, Condvar)>);

impl Preview {
    pub fn start(ctx: &egui::Context) -> Preview {
        let me = Preview(Arc::new((Mutex::new((None, None)), Condvar::new())));
        let (s, ctx) = (me.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            loop {
                let item = {
                    let Ok(mut g) = s.0.lock() else { return };
                    loop {
                        if let Some(i) = g.0.take() {
                            break i;
                        }
                        let Ok(n) = s.1.wait(g) else { return };
                        g = n;
                    }
                };
                let info = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(&item, &ctx))).unwrap_or_default();
                if let Ok(mut g) = s.0.lock() {
                    g.1 = Some((item.id, info));
                }
                ctx.request_repaint();
            }
        });
        me
    }
    pub fn request(&self, i: &Item) {
        if let Ok(mut g) = self.0.0.lock() {
            g.0 = Some(i.clone());
            self.0.1.notify_one();
        }
    }
    pub fn get(&self, id: &str) -> Option<Info> {
        let g = self.0.0.lock().ok()?;
        g.1.as_ref().filter(|x| x.0 == id).map(|x| x.1.clone())
    }
}

fn build(i: &Item, ctx: &egui::Context) -> Info {
    let mut o = Info::default();
    let Some(p) = i.path() else { return o };
    let Ok(md) = std::fs::metadata(p) else {
        o.missing = true;
        return o;
    };
    if md.is_dir() {
        let mut names: Vec<(bool, String)> = std::fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .take(2000)
            .map(|e| (!e.file_type().is_ok_and(|t| t.is_dir()), e.file_name().to_string_lossy().into_owned()))
            .filter(|x| !x.1.starts_with('.'))
            .collect();
        names.sort_by_key(|(f, n)| (*f, n.to_lowercase()));
        let n = names.len();
        o.facts.push(("Isi", if n == 0 { "Kosong".into() } else { format!("{n} item") }));
        if n > 0 {
            o.text = Some(names.iter().take(14).map(|(f, n)| if *f { n.clone() } else { format!("{n}/") }).collect::<Vec<_>>().join("\n"));
        }
    } else {
        o.facts.push(("Ukuran", size(md.len())));
        match i.kind {
            Kind::Image => {
                if let Ok((w, h)) = image::image_dimensions(p) {
                    o.facts.push(("Dimensi", format!("{w} × {h}")));
                }
                o.image = icons::picture(p, 640).map(|c| ctx.load_texture("pratinjau", c, TextureOptions::LINEAR));
            }
            _ if i.title.len() < 256 && content::readable(&i.title) => {
                o.text = content::extract(p).map(|t| head(&t)).filter(|t| !t.is_empty());
            }
            _ => {}
        }
    }
    if let Ok(t) = md.modified() {
        o.facts.push(("Diubah", when(t.into())));
    }
    if let Some(d) = p.parent() {
        o.facts.push(("Lokasi", tilde(d)));
    }
    o
}

fn head(t: &str) -> String {
    let mut out = String::new();
    let mut blank = true;
    for l in t.lines().map(|l| l.trim_end().replace('\t', "    ")).take(400) {
        if l.trim().is_empty() {
            if blank {
                continue;
            }
            blank = true;
        } else {
            blank = false;
        }
        out.extend(l.chars().take(200));
        out.push('\n');
        if out.lines().count() >= 24 {
            break;
        }
    }
    out.trim_end().to_string()
}

pub fn tilde(p: &Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(|r| r.to_path_buf())) {
        Some(r) if r.as_os_str().is_empty() => {
            if cfg!(windows) {
                "Folder pengguna".into()
            } else {
                "~".into()
            }
        }
        Some(r) if cfg!(windows) => r.display().to_string(),
        Some(r) => format!("~/{}", r.display()),
        None => p.display().to_string(),
    }
}

pub fn size(b: u64) -> String {
    let (mut v, mut i) = (b as f64, 0);
    let u = ["B", "KB", "MB", "GB", "TB"];
    while v >= 1000.0 && i < 4 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", u[i]).replace('.', ",") }
}

pub fn when(t: DateTime<Local>) -> String {
    let now = Local::now();
    let days = (now.date_naive() - t.date_naive()).num_days();
    let hm = format!("{:02}.{:02}", t.hour(), t.minute());
    const B: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
    match days {
        0 => format!("Hari ini, {hm}"),
        1 => format!("Kemarin, {hm}"),
        _ => format!("{} {} {}, {hm}", t.day(), B[t.month0() as usize], t.year()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ukuran() {
        assert_eq!(super::size(999), "999 B");
        assert_eq!(super::size(1_540_000), "1,5 MB");
    }
}
