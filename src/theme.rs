//! Warna, huruf, dan "langit": bagian atas panel mengikuti jam di komputer.

use crate::model::Kind;
use chrono::{Local, Timelike};
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Mesh, Rect, Shape, pos2};
use std::sync::Arc;

pub const REG: &str = "reg";
pub const SEMI: &str = "semi";
pub const BOLD: &str = "bold";
const ICON: &str = "ikon";
const ICON_LINE: &str = "ikon-garis";

pub fn font(f: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(f.into()))
}
pub fn med(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn icon(size: f32) -> FontId {
    font(ICON, size)
}
pub fn icon_line(size: f32) -> FontId {
    font(ICON_LINE, size)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut d = FontDefinitions::default();
    let fallback = d.families[&FontFamily::Proportional].clone();
    for (n, b) in [
        (REG, &include_bytes!("../assets/fonts/PlusJakartaSans-400.ttf")[..]),
        ("med", &include_bytes!("../assets/fonts/PlusJakartaSans-500.ttf")[..]),
        (SEMI, &include_bytes!("../assets/fonts/PlusJakartaSans-600.ttf")[..]),
        (BOLD, &include_bytes!("../assets/fonts/PlusJakartaSans-700.ttf")[..]),
        (ICON, &include_bytes!("../assets/fonts/Phosphor-Fill.ttf")[..]),
        (ICON_LINE, &include_bytes!("../assets/fonts/Phosphor.ttf")[..]),
    ] {
        d.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
        let mut chain = vec![n.to_string()];
        if n != ICON && n != ICON_LINE {
            chain.extend(fallback.iter().cloned());
        }
        d.families.insert(FontFamily::Name(n.into()), chain);
    }
    d.families.insert(FontFamily::Proportional, d.families[&FontFamily::Name("med".into())].clone());
    ctx.set_fonts(d);
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub base: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub line: Color32,
    /// Latar kotak pratinjau dan tombol.
    pub well: Color32,
    pub accent: Color32,
    pub danger: Color32,
    sky: [Color32; 3],
    /// Posisi matahari atau bulan, 0 kiri sampai 1 kanan.
    sun: f32,
    night: bool,
}

const fn c(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

impl Theme {
    pub fn new(dark: bool, langit: &str) -> Theme {
        let now = Local::now();
        let h = now.hour() as f32 + now.minute() as f32 / 60.0;
        let h = match langit {
            "pagi" => 7.0,
            "siang" => 12.0,
            "sore" => 17.0,
            "malam" => 21.0,
            _ => h,
        };
        // Matahari berjalan 05.00–18.30, bulan sisanya.
        let night = !(5.0..18.5).contains(&h);
        let sun = if night { ((h - 18.5).rem_euclid(24.0)) / 10.5 } else { (h - 5.0) / 13.5 };
        let (sky, acc_d, acc_l) = match h {
            _ if night => ([c(0x3A3FA8), c(0x5B6CE8), c(0x2AA7C9)], c(0x8E9BFF), c(0x4453D6)),
            5.0..10.0 => ([c(0xFFB35C), c(0xFF8E7A), c(0x7DB9F2)], c(0xFFB27D), c(0xC2521B)),
            10.0..15.0 => ([c(0x2F9BF4), c(0x58C7EC), c(0xFFD774)], c(0x6CC1FF), c(0x0B6FC2)),
            _ => ([c(0xFF9A4D), c(0xF0527F), c(0x7B4BC0)], c(0xFF8FA6), c(0xC22C5B)),
        };
        if dark {
            Theme {
                dark,
                base: c(0x1D2230),
                text: c(0xF1F3FA),
                dim: c(0xA9B1C6),
                faint: c(0x7E879F),
                line: alpha(Color32::WHITE, 0.08),
                well: alpha(c(0x0C1020), 0.34),
                accent: acc_d,
                danger: c(0xFF8A80),
                sky,
                sun,
                night,
            }
        } else {
            Theme {
                dark,
                base: c(0xFAFBFE),
                text: c(0x171C2B),
                dim: c(0x505A72),
                faint: c(0x747E96),
                line: alpha(c(0x1B2440), 0.10),
                well: alpha(c(0x33406B), 0.06),
                accent: acc_l,
                danger: c(0xC0262D),
                sky,
                sun,
                night,
            }
        }
    }

    /// Warna langit di titik (u, v), 0..1, sudah dicampur dengan warna dasar.
    fn sky_at(&self, u: f32, v: f32, flash: f32) -> Color32 {
        let k = u * 2.0;
        let mut col = if k < 1.0 { mix(self.sky[0], self.sky[1], k) } else { mix(self.sky[1], self.sky[2], k - 1.0) };
        // Cahaya matahari atau bulan
        let (dx, dy) = ((u - (0.08 + 0.84 * self.sun)) * 3.4, v - 0.05);
        let glow = (-(dx * dx + dy * dy) * 3.2).exp();
        let orb = if self.night { c(0xC9D6FF) } else { c(0xFFF0C2) };
        col = mix(col, orb, glow * if self.dark { 0.42 } else { 0.55 });
        let fall = (1.0 - v).powf(1.9);
        mix(self.base, col, fall * (if self.dark { 0.62 } else { 0.58 } + flash))
    }

    /// Gambar langit mengikuti sudut membulat panel.
    pub fn paint_sky(&self, p: &egui::Painter, r: Rect, radius: f32, h: f32, flash: f32) {
        const COLS: usize = 28;
        let h = h.min(r.height());
        let mut ys: Vec<f32> = (0..=12).map(|i| radius * (1.0 - (i as f32 / 12.0 * std::f32::consts::FRAC_PI_2).cos())).collect();
        if radius == 0.0 {
            ys = vec![0.0];
        }
        ys.extend((1..=22).map(|i| radius + (h - radius) * i as f32 / 22.0));
        let mut m = Mesh::default();
        for y in &ys {
            let inset = if *y < radius { radius - (radius * radius - (radius - y).powi(2)).max(0.0).sqrt() } else { 0.0 };
            for i in 0..=COLS {
                let x = r.left() + inset + (r.width() - 2.0 * inset) * i as f32 / COLS as f32;
                m.colored_vertex(pos2(x, r.top() + y), self.sky_at((x - r.left()) / r.width(), y / h, flash));
            }
        }
        let w = COLS as u32 + 1;
        for j in 0..ys.len() as u32 - 1 {
            for i in 0..COLS as u32 {
                let a = j * w + i;
                m.add_triangle(a, a + 1, a + w);
                m.add_triangle(a + 1, a + w + 1, a + w);
            }
        }
        p.add(Shape::mesh(m));
    }

    /// Kilatan yang menyapu garis di bawah kolom pencarian saat Kilat dibuka.
    pub fn paint_streak(&self, p: &egui::Painter, left: f32, right: f32, y: f32, t: f32) {
        let head = left + (right - left) * 1.35 * (1.0 - (1.0 - t).powi(2));
        let tail = (right - left) * 0.45;
        let fade = (1.0 - t).powf(0.7);
        let hot = if self.dark { mix(self.accent, Color32::WHITE, 0.6) } else { self.accent };
        let mut m = Mesh::default();
        const N: u32 = 24;
        for i in 0..=N {
            let k = i as f32 / N as f32;
            let x = (head - tail * (1.0 - k)).clamp(left, right);
            let w = 1.4 * k;
            let a = fade * k * k;
            m.colored_vertex(pos2(x, y - w), alpha(hot, a));
            m.colored_vertex(pos2(x, y + w), alpha(hot, a));
            if i > 0 {
                let b = i * 2;
                m.add_triangle(b - 2, b - 1, b);
                m.add_triangle(b - 1, b + 1, b);
            }
        }
        p.add(Shape::mesh(m));
    }
}

/// Warna tetap per nama, supaya aplikasi tanpa ikon tetap mudah dibedakan.
pub fn app_color(name: &str) -> Color32 {
    const P: [u32; 7] = [0x3F6FD8, 0xC4553B, 0x2B8C74, 0x8A56C9, 0xB7741A, 0xB8457A, 0x4A7187];
    let h = name.bytes().fold(17u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    c(P[((h ^ (h >> 9) ^ (h >> 18)) % 7) as usize])
}

/// Warna dan glif untuk item tanpa ikon sendiri.
pub fn glyph(kind: Kind, name: &str) -> (char, Color32) {
    let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    match kind {
        Kind::App => ('\u{e5da}', c(0x5C6B8F)),
        Kind::System => ('\u{e272}', c(0x66708A)),
        Kind::Calc => ('\u{e538}', c(0xE08A1E)),
        Kind::Web => ('\u{e288}', c(0x2D7FE0)),
        Kind::Bookmark => ('\u{e0ea}', c(0x2D7FE0)),
        Kind::Folder => ('\u{e24a}', c(0xD9952B)),
        Kind::Doc => match ext.as_str() {
            "pdf" => ('\u{e702}', c(0xD64545)),
            "doc" | "docx" | "docm" | "odt" | "rtf" => ('\u{eb1e}', c(0x2F6FD6)),
            "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "tsv" => ('\u{eb22}', c(0x26935A)),
            "ppt" | "pptx" | "pptm" | "odp" => ('\u{eb20}', c(0xD9662B)),
            _ => ('\u{e23a}', c(0x5F7396)),
        },
        Kind::Image => ('\u{e2ca}', c(0x1F9D9A)),
        Kind::Audio => ('\u{e340}', c(0x8A56C9)),
        Kind::Video => ('\u{e792}', c(0xC2497E)),
        Kind::Archive => ('\u{e390}', c(0x9A7347)),
        Kind::Code => ('\u{e914}', c(0x3C8074)),
        Kind::Other => ('\u{e230}', c(0x727C92)),
    }
}

pub fn sys_glyph(s: crate::model::Sys) -> char {
    use crate::model::Sys::*;
    match s {
        Lock => '\u{e308}',
        Sleep => '\u{e330}',
        Restart | Reindex => '\u{e036}',
        Shutdown => '\u{e3da}',
        Logout => '\u{e42a}',
        Theme("terang") => '\u{e472}',
        Theme(_) => '\u{e6c8}',
        Settings => '\u{e272}',
        Autostart => '\u{e676}',
        Shortcut => '\u{e782}',
        Quit => '\u{e4f8}',
    }
}
