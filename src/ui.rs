use crate::{
    config,
    engine::{Results, Shared},
    files::LAST_SCAN_MS,
    icons::Icons,
    matcher,
    model::*,
    platform,
    preview::{Info, Preview},
    theme::{self, BOLD, REG, SEMI, Theme, alpha, font, glyph, icon, icon_line, med, mix},
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Galley, Id, Key, Modifiers, Painter, Pos2, Rect, Sense, Shadow, Shape, Stroke, StrokeKind,
    TextFormat, Ui, UiBuilder, Vec2, ViewportCommand, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::*},
    },
    time::{Duration, Instant, SystemTime},
};

pub const PANEL_W: f32 = 800.0;
const PANEL_H: f32 = 572.0;
/// Ruang di sekeliling panel untuk bayangan.
const PAD: Vec2 = vec2(48.0, 28.0);
const PAD_BOTTOM: f32 = 64.0;
const HEAD: f32 = 66.0;
const CHIPS: f32 = 44.0;
const FOOT: f32 = 38.0;
const ROW: f32 = 48.0;
const TILE_H: f32 = 98.0;
const LIST_W: f32 = 452.0;

pub fn window_size(flat: bool) -> Vec2 {
    if flat { vec2(PANEL_W, PANEL_H) } else { vec2(PANEL_W + PAD.x * 2.0, PANEL_H + PAD.y + PAD_BOTTOM) }
}

/// Permintaan dari pintasan global atau proses kedua.
pub const TOGGLE: u8 = 1;
pub const QUIT: u8 = 2;

pub struct Boot {
    pub shared: Arc<Shared>,
    pub signal: Arc<AtomicU8>,
    pub visible: bool,
    /// Wayland asli: jendela tidak bisa disembunyikan, jadi tutup = keluar.
    pub oneshot: bool,
    pub flat: bool,
    pub notice: Option<String>,
    pub _keep: Option<global_hotkey::GlobalHotKeyManager>,
}

pub struct App {
    b: Boot,
    icons: Icons,
    preview: Preview,
    th: Theme,
    query: String,
    filter: Filter,
    asked: u64,
    res: Option<Results>,
    sel: usize,
    scroll_to_sel: bool,
    enter: Option<Modifiers>,
    confirm: Option<String>,
    toast: Option<(String, bool, Instant)>,
    shown_at: Instant,
    had_focus: bool,
    height: f32,
    sel_y: Option<f32>,
    mouse: Option<Pos2>,
    prev_item: String,
    last_index: Instant,
    cfg_time: Option<SystemTime>,
    has_selection: bool,
    hidden_once: bool,
    focus_try: Option<Instant>,
}

fn cfg_time() -> Option<SystemTime> {
    std::fs::metadata(config::config_path()).and_then(|m| m.modified()).ok()
}

impl App {
    pub fn new(ctx: &egui::Context, b: Boot) -> App {
        theme::install_fonts(ctx);
        let cfg = b.shared.config();
        let s = b.shared.clone();
        let mut a = App {
            icons: Icons::start(ctx),
            preview: Preview::start(ctx),
            th: Theme::new(true, "malam"),
            query: String::new(),
            filter: Filter::All,
            asked: 0,
            res: None,
            sel: 0,
            scroll_to_sel: false,
            enter: None,
            confirm: None,
            toast: None,
            shown_at: Instant::now(),
            had_focus: false,
            height: HEAD,
            sel_y: None,
            mouse: None,
            prev_item: String::new(),
            last_index: Instant::now(),
            cfg_time: cfg_time(),
            has_selection: false,
            hidden_once: false,
            focus_try: None,
            b,
        };
        a.apply_theme(ctx, &cfg);
        a.index(&s);
        a.ask();
        a
    }

    fn index(&mut self, s: &Arc<Shared>) {
        self.last_index = Instant::now();
        // Data baru datang: ulangi kueri yang sedang tampil.
        let sig = self.b.signal.clone();
        s.reindex(move || {
            sig.fetch_or(REFRESH, SeqCst);
        });
    }

    fn apply_theme(&mut self, ctx: &egui::Context, cfg: &config::Config) {
        let dark = match cfg.tema.as_str() {
            "gelap" => true,
            "terang" => false,
            _ => ctx.system_theme().map(|t| t == egui::Theme::Dark).or_else(platform::dark_mode).unwrap_or(true),
        };
        self.th = Theme::new(dark, &cfg.langit);
        let t = self.th;
        let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.selection.bg_fill = mix(t.base, t.accent, 0.45);
        v.selection.stroke = Stroke::new(1.0, t.text);
        v.text_cursor.stroke = Stroke::new(2.0, t.accent);
        v.extreme_bg_color = Color32::TRANSPARENT;
        let th = if dark { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.set_theme(th);
        ctx.set_visuals_of(th, v);
        ctx.all_styles_mut(|s| {
            s.spacing.scroll = egui::style::ScrollStyle::thin();
            s.spacing.item_spacing = Vec2::ZERO;
            s.interaction.selectable_labels = false;
        });
    }

    fn ask(&mut self) {
        self.asked = self.b.shared.query(&self.query, self.filter);
        self.confirm = None;
    }

    fn show(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        // Pengaturan yang baru disimpan langsung berlaku.
        let t = cfg_time();
        if t != self.cfg_time {
            self.cfg_time = t;
            let (c, err) = config::load();
            *self.b.shared.cfg.write().unwrap_or_else(|e| e.into_inner()) = c;
            if let Some(e) = err {
                self.say(e, false);
            }
            self.last_index = Instant::now() - Duration::from_secs(3600);
        }
        let cfg = self.b.shared.config();
        self.apply_theme(ctx, &cfg);
        self.query.clear();
        self.filter = Filter::All;
        self.sel = 0;
        self.sel_y = None;
        self.height = HEAD + CHIPS;
        self.ask();
        // Makin lama pemindaian, makin jarang diulang.
        let gap = (LAST_SCAN_MS.load(Relaxed) / 1000 * 40).max(60);
        if self.last_index.elapsed().as_secs() > gap {
            let s = self.b.shared.clone();
            self.index(&s);
        }
        if let Some(w) = frame.winit_window() {
            place(w);
            platform::before_show(w);
            #[cfg(windows)]
            if self.b.flat {
                // Windows 11 membulatkan sudutnya sendiri.
                use winit::platform::windows::{CornerPreference, WindowExtWindows};
                w.set_corner_preference(CornerPreference::Round);
            }
        }
        // Kabar dari awal jalan ditunda sampai jendelanya terlihat.
        if let Some(m) = self.b.notice.take() {
            self.say(m, false);
        }
        self.b.visible = true;
        self.had_focus = false;
        self.shown_at = Instant::now();
        self.focus_try = None;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.request_repaint();
    }

    fn hide(&mut self, ctx: &egui::Context) {
        if self.b.oneshot {
            platform::cleanup();
            std::process::exit(0);
        }
        self.b.visible = false;
        self.enter = None;
        self.toast = None;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }

    fn say(&mut self, m: String, ok: bool) {
        self.toast = Some((m, ok, Instant::now()));
    }

    fn items(&self) -> impl Iterator<Item = &Item> {
        self.res.iter().flat_map(|r| r.groups.iter().flat_map(|g| g.items.iter()))
    }
    fn tiles(&self) -> usize {
        match &self.res {
            Some(r) if r.query.trim().is_empty() && self.filter == Filter::All => {
                r.groups.first().filter(|g| g.items.first().is_some_and(|i| i.kind == Kind::App)).map_or(0, |g| g.items.len())
            }
            _ => 0,
        }
    }

    fn run(&mut self, ctx: &egui::Context, idx: usize, m: Modifiers) {
        let Some(it) = self.items().nth(idx).cloned() else { return };
        let mut close = true;
        let r = match &it.action {
            Action::Open(p) if m.command => platform::reveal(p),
            Action::Open(p) if !p.exists() => {
                close = false;
                Err("File ini sudah dipindah atau dihapus.".into())
            }
            Action::Open(p) => platform::open(p),
            Action::Launch(l) => platform::launch(l, m.command && m.shift),
            Action::Url(u) => platform::open_url(u),
            Action::Copy(s) => {
                ctx.copy_text(s.clone());
                self.say(format!("{} disalin", it.title), true);
                close = false;
                Ok(())
            }
            Action::Sys(s) => {
                if s.needs_confirm() && self.confirm.as_deref() != Some(&it.id) {
                    self.confirm = Some(it.id.clone());
                    return;
                }
                close = false;
                let s = *s;
                match s {
                    Sys::Theme(t) => {
                        let r = config::set_str("tema", t).map_err(|e| format!("Tema gagal disimpan: {e}"));
                        if r.is_ok() {
                            let c = config::load().0;
                            *self.b.shared.cfg.write().unwrap_or_else(|e| e.into_inner()) = c.clone();
                            self.cfg_time = cfg_time();
                            self.apply_theme(ctx, &c);
                        }
                        r
                    }
                    Sys::Settings => {
                        close = true;
                        platform::open(&config::config_path())
                    }
                    Sys::Reindex => {
                        let sh = self.b.shared.clone();
                        self.index(&sh);
                        Ok(())
                    }
                    Sys::Autostart => {
                        let on = !platform::autostart();
                        let r = platform::set_autostart(on);
                        if r.is_ok() {
                            self.say(if on { "Kilat akan jalan saat login" } else { "Kilat tidak lagi jalan saat login" }.into(), true);
                        }
                        self.ask();
                        r
                    }
                    Sys::Shortcut => {
                        let key = self.b.shared.config().pintasan;
                        let r = platform::install_shortcut(&key);
                        if r.is_ok() {
                            self.say(format!("{key} siap dipakai"), true);
                        }
                        r
                    }
                    Sys::Quit => {
                        platform::cleanup();
                        std::process::exit(0);
                    }
                    s => {
                        close = true;
                        platform::system(s)
                    }
                }
            }
        };
        match r {
            Ok(()) => {
                if it.kind != Kind::Calc
                    && !it.id.starts_with("web:")
                    && let Ok(mut u) = self.b.shared.usage.lock()
                {
                    u.record(&it.id, &self.query);
                }
                if close {
                    self.hide(ctx);
                }
            }
            Err(e) => self.say(e, false),
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let n = self.items().count();
        let tiles = self.tiles();
        let (mut mv, mut horizontal) = (0i32, 0i32);
        let mut pick = None;
        let mut esc = false;
        let mut step = 0;
        let mut copy = false;
        let mut enter = None;
        ctx.input_mut(|i| {
            for (k, d) in [(Key::ArrowDown, 1), (Key::ArrowUp, -1), (Key::PageDown, 6), (Key::PageUp, -6)] {
                mv += d * i.count_and_consume_key(Modifiers::NONE, k) as i32;
            }
            for (k, d) in [(Key::N, 1), (Key::J, 1), (Key::P, -1), (Key::K, -1)] {
                mv += d * i.count_and_consume_key(Modifiers::CTRL, k) as i32;
            }
            if self.sel < tiles && self.query.is_empty() {
                horizontal += i.count_and_consume_key(Modifiers::NONE, Key::ArrowRight) as i32;
                horizontal -= i.count_and_consume_key(Modifiers::NONE, Key::ArrowLeft) as i32;
            }
            // Shift dulu: consume_key(NONE) juga menerima kombinasi dengan Shift.
            step -= i.count_and_consume_key(Modifiers::SHIFT, Key::Tab) as i32;
            step += i.count_and_consume_key(Modifiers::NONE, Key::Tab) as i32;
            esc = i.consume_key(Modifiers::NONE, Key::Escape);
            for (j, k) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9].into_iter().enumerate()
            {
                if i.consume_key(Modifiers::ALT, k) {
                    pick = Some(j);
                }
            }
            i.events.retain(|e| match e {
                egui::Event::Key { key: Key::Enter, pressed, modifiers, .. } => {
                    if *pressed {
                        enter = Some(*modifiers);
                    }
                    false
                }
                egui::Event::Copy if !self.has_selection => {
                    copy = true;
                    false
                }
                _ => true,
            });
        });
        if step != 0 {
            self.set_filter(self.filter.step(step));
        }
        if n > 0 && (mv != 0 || horizontal != 0) {
            let s = self.sel as i32;
            let last = n as i32 - 1;
            let mut t = s;
            if horizontal != 0 {
                t = (s + horizontal).clamp(0, tiles as i32 - 1);
            } else if s < tiles as i32 {
                // Petak aplikasi berjajar mendatar: turun berarti ke daftar di bawahnya.
                if mv > 0 && last >= tiles as i32 {
                    t = tiles as i32 + mv - 1;
                }
            } else if mv < 0 && s + mv < tiles as i32 {
                t = if tiles > 0 {
                    0
                } else if s == 0 {
                    last
                } else {
                    0
                };
            } else if mv > 0 && s == last {
                t = 0;
            } else {
                t = s + mv;
            }
            self.sel = t.clamp(0, last) as usize;
            self.scroll_to_sel = true;
            self.confirm = None;
        }
        if copy {
            let chosen = self.items().nth(self.sel).cloned();
            if let Some(it) = chosen {
                let (text, what) = match &it.action {
                    Action::Open(p) => (p.to_string_lossy().into_owned(), "Lokasi file"),
                    Action::Url(u) => (u.clone(), "Alamat web"),
                    Action::Copy(s) => (s.clone(), "Hasil hitungan"),
                    _ => (it.title.clone(), "Nama"),
                };
                ctx.copy_text(text);
                self.say(format!("{what} disalin"), true);
            }
        }
        if let Some(j) = pick {
            self.run(ctx, j, Modifiers::NONE);
        }
        if enter.is_some() {
            self.enter = enter;
        }
        if esc {
            if self.confirm.is_some() {
                self.confirm = None;
            } else if self.query.is_empty() {
                self.hide(ctx);
            } else {
                self.query.clear();
                self.ask();
            }
        }
    }

    fn set_filter(&mut self, f: Filter) {
        self.filter = f;
        self.sel = 0;
        self.ask();
    }

    /// Ambil hasil terbaru, dan pertahankan pilihan kalau kuerinya sama.
    fn receive(&mut self) {
        let new = self.b.shared.results.lock().ok().and_then(|mut g| g.take());
        if let Some(r) = new.filter(|r| r.seq == self.asked) {
            let same = self.res.as_ref().is_some_and(|o| o.query == r.query && o.seq + 1 >= r.seq);
            let keep = if same && self.sel > 0 { self.items().nth(self.sel).map(|i| i.id.clone()) } else { None };
            self.res = Some(r);
            self.sel = keep.and_then(|id| self.items().position(|i| i.id == id)).unwrap_or(0);
            if self.sel == 0 {
                self.scroll_to_sel = true;
            }
        }
    }
}

/// Bit tambahan di `signal`: indeks berubah.
const REFRESH: u8 = 4;

/// Tengah atas, di monitor tempat kursor berada.
fn place(w: &winit::window::Window) {
    let mons: Vec<_> = w.available_monitors().collect();
    let at = platform::cursor();
    let m = at
        .and_then(|(x, y)| {
            mons.iter().find(|m| {
                let (p, s) = (m.position(), m.size());
                x >= p.x && y >= p.y && x < p.x + s.width as i32 && y < p.y + s.height as i32
            })
        })
        .cloned()
        .or_else(|| w.current_monitor())
        .or_else(|| mons.first().cloned());
    let Some(m) = m else { return };
    let (p, s, o) = (m.position(), m.size(), w.outer_size());
    let x = p.x + (s.width as i32 - o.width as i32) / 2;
    let y = p.y + ((s.height as i32 - o.height as i32).max(0) as f32 * 0.42) as i32;
    w.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let sig = self.b.signal.swap(0, SeqCst);
        if sig & QUIT != 0 {
            platform::cleanup();
            std::process::exit(0);
        }
        if sig & REFRESH != 0 {
            self.asked = self.b.shared.query(&self.query, self.filter);
        }
        if sig & TOGGLE != 0 {
            // Terbuka tapi belum pernah dapat fokus berarti pengguna belum bisa memakainya: munculkan lagi.
            if self.b.visible && self.had_focus { self.hide(ctx) } else { self.show(ctx, frame) }
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.b.visible {
            // eframe selalu memunculkan jendela sesudah bingkai pertama.
            // Cukup sekali: tiap perintah memicu gambar ulang.
            if !std::mem::replace(&mut self.hidden_once, true) {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
            return;
        }
        if self.shown_at.elapsed() < Duration::from_millis(30)
            && self.b.oneshot
            && let Some(w) = frame.winit_window()
        {
            w.focus_window();
        }
        let cfg_anim = self.b.shared.cfg.read().map_or(true, |c| c.animasi);
        let cfg_close = self.b.shared.cfg.read().map_or(true, |c| c.tutup_saat_pindah);
        // Status dari egui bisa basi sesudah jendela disembunyikan, jadi tanya server dulu.
        let focused = frame.winit_window().and_then(|w| platform::focused(&w)).or_else(|| ctx.input(|i| i.viewport().focused));
        if focused == Some(true) {
            self.had_focus = true;
        } else if focused == Some(false) && self.had_focus && cfg_close {
            self.hide(&ctx);
            return;
        }
        if !self.had_focus && self.shown_at.elapsed() < Duration::from_secs(1) {
            // Sistem kadang menolak permintaan fokus pertama; ulangi sebentar.
            if self.focus_try.is_none_or(|t| t.elapsed() > Duration::from_millis(70)) {
                self.focus_try = Some(Instant::now());
                if !frame.winit_window().is_some_and(|w| platform::take_focus(&w)) {
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(75));
        }
        self.receive();
        self.keys(&ctx);
        if !self.b.visible {
            return;
        }

        let t = self.th;
        let age = self.shown_at.elapsed().as_secs_f32();
        let open = if cfg_anim { (age / 0.13).min(1.0) } else { 1.0 };
        let ease = 1.0 - (1.0 - open).powi(3);
        let full = ui.max_rect();
        let flat = self.b.flat;
        let target = self.body_height() + HEAD + CHIPS + FOOT;
        if flat {
            self.height = PANEL_H;
        } else if cfg_anim {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            self.height += (target - self.height) * (1.0 - (-dt * 24.0).exp());
            if (target - self.height).abs() < 0.5 {
                self.height = target;
            } else {
                ctx.request_repaint();
            }
        } else {
            self.height = target;
        }
        let pad = if flat { Vec2::ZERO } else { PAD };
        let r = Rect::from_min_size(full.min + pad + vec2(0.0, -8.0 * (1.0 - ease)), vec2(PANEL_W, self.height));
        let radius = if flat { 0.0 } else { 20.0 };

        // Klik di luar panel menutup Kilat.
        if ui.interact(full, Id::unique("luar"), Sense::click()).clicked() && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| r.contains(p))
        {
            self.hide(&ctx);
            return;
        }
        ui.interact(r, Id::unique("panel"), Sense::click());

        ui.set_opacity(ease);
        let p = ui.painter().clone();
        let cr = CornerRadius::same(radius as u8);
        if !flat {
            let sh = |y: i8, blur: u8, a: f32| Shadow { offset: [0, y], blur, spread: 0, color: alpha(Color32::BLACK, a) };
            p.add(sh(16, 46, if t.dark { 0.46 } else { 0.26 }).as_shape(r, cr));
            p.add(sh(2, 8, if t.dark { 0.30 } else { 0.12 }).as_shape(r, cr));
        }
        p.rect_filled(r, cr, t.base);
        let flash = if cfg_anim { (1.0 - age / 0.42).clamp(0.0, 1.0).powi(2) * 0.22 } else { 0.0 };
        t.paint_sky(&p, r, radius, 210.0, flash);
        let edge = if t.dark { alpha(Color32::WHITE, 0.13) } else { alpha(Color32::from_rgb(27, 36, 64), 0.16) };
        p.rect_stroke(r, cr, Stroke::new(1.0, edge), if flat { StrokeKind::Inside } else { StrokeKind::Outside });

        self.header(ui, r, &t);
        self.chips(ui, r, &t);
        let body = Rect::from_min_max(pos2(r.left(), r.top() + HEAD + CHIPS), pos2(r.right(), r.bottom() - FOOT));
        if body.height() > 4.0 {
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(body);
                self.body(ui, body, &t, cfg_anim);
            });
        }
        self.footer(ui, r, &t);

        if cfg_anim && age < 0.6 {
            t.paint_streak(&p, r.left() + 22.0, r.right() - 22.0, r.top() + HEAD - 2.0, (age / 0.6).clamp(0.0, 1.0));
            ctx.request_repaint();
        }

        // Enter dijalankan setelah hasil untuk teks terakhir tiba.
        if let Some(m) = self.enter
            && self.res.as_ref().is_some_and(|r| r.seq == self.asked)
        {
            self.enter = None;
            self.run(&ctx, self.sel, m);
        }
        if let Some((_, _, at)) = &self.toast {
            let left = Duration::from_secs(6).saturating_sub(at.elapsed());
            if left.is_zero() {
                self.toast = None;
            }
            ctx.request_repaint_after(left);
        }
    }
}

// ---------------------------------------------------------------------------
// Bagian-bagian panel

impl App {
    fn header(&mut self, ui: &mut Ui, r: Rect, t: &Theme) {
        let p = ui.painter().clone();
        let y = r.top() + HEAD / 2.0 + 3.0;
        p.text(pos2(r.left() + 36.0, y + 2.5), Align2::CENTER_CENTER, '\u{e2de}', icon(25.0), t.text);
        let box_ = Rect::from_min_max(pos2(r.left() + 62.0, r.top() + 10.0), pos2(r.right() - 24.0, r.top() + HEAD));
        let hint = match self.filter {
            Filter::All => "Cari aplikasi, file, atau web",
            Filter::Apps => "Cari aplikasi",
            Filter::Docs => "Cari nama dokumen",
            Filter::Media => "Cari gambar, musik, atau video",
            Filter::Folders => "Cari folder",
            Filter::Inside => "Cari kalimat di dalam dokumen",
            Filter::Web => "Cari di web atau buka bookmark",
        };
        let soft = if t.dark { alpha(Color32::WHITE, 0.62) } else { alpha(t.text, 0.62) };
        let out = ui
            .scope_builder(UiBuilder::new().max_rect(box_).layout(egui::Layout::left_to_right(Align::Center)), |ui| {
                egui::TextEdit::singleline(&mut self.query)
                    .id(Id::unique("cari"))
                    .font(med(23.0))
                    .text_color(t.text)
                    .frame(egui::Frame::NONE)
                    .desired_width(box_.width())
                    .lock_focus(true)
                    .show(ui)
            })
            .inner;
        if self.query.is_empty() {
            p.text(pos2(box_.left() + 1.0, out.galley_pos.y), Align2::LEFT_TOP, hint, med(23.0), soft);
        }
        self.has_selection = out.cursor_range.is_some_and(|c| !c.is_empty());
        let resp = out.response.response;
        if resp.changed() {
            self.sel = 0;
            self.ask();
        }
        if !resp.has_focus() {
            resp.request_focus();
        }
    }

    fn chips(&mut self, ui: &mut Ui, r: Rect, t: &Theme) {
        let mut x = r.left() + 20.0;
        let y = r.top() + HEAD + 5.0;
        let mut click = None;
        for f in Filter::ALL {
            let on = f == self.filter;
            let g = ui.painter().layout_no_wrap(f.label().into(), font(if on { SEMI } else { "med" }, 13.0), if on { t.base } else { t.text });
            let c = Rect::from_min_size(pos2(x, y), vec2(g.size().x + 24.0, 27.0));
            let resp = ui.interact(c, Id::unique(("saring", f.label())), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if on {
                ui.painter().rect_filled(c, 14, t.text);
            } else if resp.hovered() {
                ui.painter().rect_filled(c, 14, alpha(t.text, 0.10));
            }
            ui.painter().galley(pos2(x + 12.0, c.center().y - g.size().y / 2.0), g, t.text);
            if resp.clicked() {
                click = Some(f);
            }
            x = c.right() + 4.0;
        }
        if let Some(f) = click {
            self.set_filter(f);
        }
    }

    fn body_height(&self) -> f32 {
        let max = PANEL_H - HEAD - CHIPS - FOOT;
        let Some(r) = &self.res else { return 0.0 };
        if self.items().next().is_none() {
            return 132.0;
        }
        let tiles = self.tiles();
        let list: f32 = r
            .groups
            .iter()
            .enumerate()
            .map(|(i, g)| if i == 0 && tiles > 0 { 30.0 + TILE_H + 6.0 } else { 30.0 + ROW * g.items.len() as f32 })
            .sum::<f32>()
            + 10.0;
        // Pratinjau butuh ruang yang cukup.
        let min = if tiles > 0 { 0.0 } else { 306.0 };
        list.clamp(min, max)
    }

    fn body(&mut self, ui: &mut Ui, body: Rect, t: &Theme, anim: bool) {
        let Some(res) = self.res.take() else { return };
        let ctx = ui.ctx().clone();
        let n: usize = res.groups.iter().map(|g| g.items.len()).sum();
        if n == 0 {
            self.empty(ui, body, t, &res);
            self.res = Some(res);
            return;
        }
        self.sel = self.sel.min(n - 1);
        let tiles = if res.query.trim().is_empty() && self.filter == Filter::All {
            res.groups.first().filter(|g| g.items[0].kind == Kind::App).map_or(0, |g| g.items.len())
        } else {
            0
        };
        let split = tiles == 0;
        let list_r = if split { Rect::from_min_max(body.min, pos2(body.left() + LIST_W, body.bottom())) } else { body };
        let moved = {
            let m = ctx.input(|i| i.pointer.hover_pos());
            let old = std::mem::replace(&mut self.mouse, m);
            old.is_some() && m != old
        };
        let mut click: Option<(usize, Modifiers)> = None;
        let mut hover = None;
        let scroll = std::mem::take(&mut self.scroll_to_sel);
        let more = ui.scope_builder(UiBuilder::new().max_rect(list_r), |ui| {
            let o = egui::ScrollArea::vertical()
                .id_salt(("daftar", self.filter.label()))
                .auto_shrink(false)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    // Penyorot digambar di bawah baris, tapi posisinya baru diketahui nanti.
                    let back = ui.painter().add(Shape::Noop);
                    let mut target: Option<Rect> = None;
                    let mut i = 0;
                    let w = list_r.width();
                    for (gi, g) in res.groups.iter().enumerate() {
                        let (hr, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
                        ui.painter().text(pos2(hr.left() + 22.0, hr.bottom() - 7.0), Align2::LEFT_BOTTOM, g.title, font(SEMI, 12.0), t.dim);
                        if gi == 0 && tiles > 0 {
                            let (row, _) = ui.allocate_exact_size(vec2(w, TILE_H + 6.0), Sense::hover());
                            let tw = (w - 28.0) / 7.0;
                            for it in &g.items {
                                let c =
                                    Rect::from_min_size(pos2(row.left() + 14.0 + tw * i as f32, row.top()), vec2(tw, TILE_H)).shrink2(vec2(2.0, 0.0));
                                let resp = ui.interact(c, Id::unique(("petak", i)), Sense::click());
                                if i == self.sel {
                                    target = Some(c);
                                    if scroll {
                                        ui.scroll_to_rect(hr.union(c), None);
                                    }
                                }
                                self.item_icon(ui.painter(), Rect::from_center_size(pos2(c.center().x, c.top() + 38.0), Vec2::splat(46.0)), it);
                                let g = line(ui.painter(), &it.title, &[], font("med", 12.5), t.text, tw - 14.0);
                                ui.painter().galley(pos2(c.center().x - g.size().x / 2.0, c.top() + 71.0), g, t.text);
                                if resp.clicked() {
                                    click = Some((i, ctx.input(|i| i.modifiers)));
                                }
                                if resp.hovered() {
                                    hover = Some(i);
                                }
                                i += 1;
                            }
                            continue;
                        }
                        for it in &g.items {
                            let (rr, resp) = ui.allocate_exact_size(vec2(w, ROW), Sense::click());
                            let c = rr.shrink2(vec2(12.0, 1.0));
                            if i == self.sel {
                                target = Some(c);
                                if scroll {
                                    // Ikutkan judul kelompok saat pilihan ada di baris pertamanya.
                                    ui.scroll_to_rect(if i == 0 { hr.union(rr) } else { rr.expand2(vec2(0.0, 8.0)) }, None);
                                }
                            }
                            if ui.is_rect_visible(rr) {
                                self.row(ui.painter(), c, it, &res.toks, i == self.sel, t);
                            }
                            if resp.clicked() {
                                click = Some((i, ctx.input(|i| i.modifiers)));
                            }
                            if resp.hovered() {
                                hover = Some(i);
                            }
                            i += 1;
                        }
                    }
                    ui.add_space(10.0);
                    if let Some(c) = target {
                        let org = ui.min_rect().top();
                        let want = c.top() - org;
                        let y = match self.sel_y {
                            // Geser halus antarbaris; petak dan lompatan jauh langsung pindah.
                            Some(y) if anim && tiles == 0 && (want - y).abs() < ROW * 3.0 => {
                                let dt = ctx.input(|i| i.stable_dt).min(0.05);
                                let n = y + (want - y) * (1.0 - (-dt * 38.0).exp());
                                if (want - n).abs() < 0.4 { want } else { n }
                            }
                            _ => want,
                        };
                        if y != want {
                            ctx.request_repaint();
                        }
                        self.sel_y = Some(y);
                        let c = c.translate(vec2(0.0, y - want));
                        ui.painter().set(back, Shape::rect_filled(c, 11, alpha(t.accent, if t.dark { 0.20 } else { 0.15 })));
                    }
                });
            o.content_size.y - o.state.clamped_offset().y - o.inner_rect.height()
        });
        // Pudar di tepi bawah: masih ada hasil lain.
        let k = (more.inner / 24.0).clamp(0.0, 1.0);
        if k > 0.0 {
            fade(ui.painter(), Rect::from_min_max(pos2(list_r.left(), list_r.bottom() - 34.0), list_r.max), t.base, k);
        }
        if let Some(h) = hover
            && moved
            && h != self.sel
        {
            self.sel = h;
            self.confirm = None;
        }
        if split && let Some(it) = res.groups.iter().flat_map(|g| &g.items).nth(self.sel) {
            let key = format!("{}{}", it.id, it.sub);
            if key != self.prev_item {
                self.prev_item = key;
                self.preview.request(it);
            }
            let pr = Rect::from_min_max(pos2(list_r.right() + 4.0, body.top() + 8.0), pos2(body.right() - 18.0, body.bottom() - 12.0));
            self.detail(ui, pr, it, &res, t);
        }
        if res.partial {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.res = Some(res);
        if let Some((i, m)) = click {
            self.sel = i;
            self.run(&ctx, i, m);
        }
    }

    fn row(&self, p: &Painter, c: Rect, it: &Item, toks: &[String], on: bool, t: &Theme) {
        self.item_icon(p, Rect::from_center_size(pos2(c.left() + 27.0, c.center().y), Vec2::splat(32.0)), it);
        let x = c.left() + 54.0;
        let w = c.right() - x - if on { 34.0 } else { 14.0 };
        // Daftar "Terakhir diubah" lebar, jadi waktunya muat di kanan.
        let mut w = w;
        if let Some(m) = it.mtime.filter(|_| toks.is_empty() && c.width() > LIST_W)
            && let Some(d) = chrono::DateTime::from_timestamp(m as i64, 0)
        {
            let g = p.layout_no_wrap(crate::preview::when(d.into()), font(REG, 12.5), t.dim);
            let at = c.right() - 40.0 - g.size().x;
            p.galley(pos2(at, c.center().y - g.size().y / 2.0), g, t.dim);
            w = at - x - 16.0;
        }
        let hl: &[String] = if it.kind == Kind::Calc { &[] } else { toks };
        let inside = it.snippet.is_some();
        let title = line(p, &it.title, if inside { &[] } else { hl }, font(if it.kind == Kind::Calc { SEMI } else { "med" }, 14.5), t.text, w);
        let ask = self.confirm.as_deref() == Some(&it.id);
        let (sub, col) =
            if ask { ("Tekan Enter sekali lagi untuk lanjut, Esc untuk batal", t.danger) } else { (it.snippet.as_deref().unwrap_or(&it.sub), t.dim) };
        if sub.is_empty() {
            p.galley(pos2(x, c.center().y - title.size().y / 2.0), title, t.text);
        } else {
            let sub = line(p, sub, if inside { hl } else { &[] }, font(REG, 12.0), col, w);
            let y = c.center().y - (title.size().y + sub.size().y) / 2.0;
            let h = title.size().y;
            p.galley(pos2(x, y), title, t.text);
            p.galley(pos2(x, y + h), sub, col);
        }
        if on {
            p.text(pos2(c.right() - 19.0, c.center().y), Align2::CENTER_CENTER, '\u{e044}', icon_line(16.0), t.dim);
        }
    }

    fn item_icon(&self, p: &Painter, r: Rect, it: &Item) {
        if let Some(tex) = self.icons.get(&it.icon) {
            let s = tex.resolution_vec2();
            let thumb = matches!(it.icon, Icon::Thumb(_));
            let uv = if thumb {
                // Potong jadi persegi
                let k = vec2(s.min_elem() / s.x, s.min_elem() / s.y);
                Rect::from_center_size(pos2(0.5, 0.5), k)
            } else {
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
            };
            let dst = if thumb { r.shrink(1.0) } else { Rect::from_center_size(r.center(), s * (r.width() / s.max_elem())) };
            p.add(egui::epaint::RectShape::filled(dst, if thumb { r.width() * 0.2 } else { 0.0 }, Color32::WHITE).with_texture(tex.id(), uv));
            return;
        }
        let (g, col) = match &it.action {
            Action::Sys(s) => (theme::sys_glyph(*s), glyph(it.kind, "").1),
            _ => glyph(it.kind, &it.title),
        };
        let col = if it.kind == Kind::App { theme::app_color(&it.title) } else { col };
        let b = r.shrink(r.width() * 0.05);
        p.rect_filled(b, b.width() * 0.26, col);
        if it.kind == Kind::App {
            // Aplikasi tanpa ikon: huruf depannya.
            let ch: String = it.title.chars().next().into_iter().flat_map(|c| c.to_uppercase()).collect();
            p.text(b.center(), Align2::CENTER_CENTER, ch, font(BOLD, b.width() * 0.5), Color32::WHITE);
        } else {
            p.text(b.center(), Align2::CENTER_CENTER, g, icon(b.width() * 0.62), Color32::WHITE);
        }
    }

    fn detail(&self, ui: &mut Ui, r: Rect, it: &Item, res: &Results, t: &Theme) {
        let p = ui.painter().with_clip_rect(r.expand(2.0));
        p.rect_filled(r, 14, t.well);
        let inner = r.shrink(18.0);
        if it.kind == Kind::Calc {
            let a = wrap(&p, &it.sub, font(REG, 15.0), t.dim, inner.width(), 3);
            let mut size = 38.0;
            let mut b = wrap(&p, &it.title, font(BOLD, size), t.text, inner.width(), 1);
            while b.elided && size > 18.0 {
                size -= 3.0;
                b = wrap(&p, &it.title, font(BOLD, size), t.text, inner.width(), 1);
            }
            let y = inner.center().y - (a.size().y + b.size().y + 6.0) / 2.0;
            let h = a.size().y;
            p.galley(pos2(inner.left(), y), a, t.dim);
            p.galley(pos2(inner.left(), y + h + 6.0), b, t.text);
            return;
        }
        let info: Info = self.preview.get(&it.id).unwrap_or_default();
        if !it.kind.is_file() {
            self.item_icon(&p, Rect::from_min_size(inner.min + vec2(0.0, 4.0), Vec2::splat(76.0)), it);
            let name = wrap(&p, &it.title, font(BOLD, 21.0), t.text, inner.width(), 3);
            let y = inner.top() + 98.0;
            let h = name.size().y;
            p.galley(pos2(inner.left(), y), name, t.text);
            let sub = match &it.action {
                Action::Url(u) if it.kind == Kind::Bookmark => u.clone(),
                _ => it.sub.clone(),
            };
            let g = wrap(&p, &sub, font(REG, 13.5), t.dim, inner.width(), 4);
            p.galley(pos2(inner.left(), y + h + 6.0), g, t.dim);
            return;
        }
        // Keterangan menempel di bawah, sisanya untuk pratinjau.
        let mut y = inner.bottom();
        for (k, v) in info.facts.iter().rev() {
            let g = wrap(&p, v, font("med", 12.5), t.text, inner.width() - 72.0, 2);
            y -= g.size().y;
            p.text(pos2(inner.left(), y), Align2::LEFT_TOP, k, font(REG, 12.5), t.faint);
            p.galley(pos2(inner.left() + 72.0, y), g, t.text);
            y -= 5.0;
        }
        let name = wrap(&p, &it.title, font(BOLD, 15.5), t.text, inner.width(), 2);
        y -= name.size().y + 4.0;
        p.galley(pos2(inner.left(), y), name, t.text);
        let area = Rect::from_min_max(inner.min, pos2(inner.right(), y - 12.0));
        if area.height() < 40.0 {
            return;
        }
        if info.missing {
            let g =
                wrap(&p, "File ini sudah tidak ada di lokasi itu. Pindai ulang untuk memperbarui daftar.", font(REG, 13.0), t.dim, area.width(), 4);
            p.galley(area.min, g, t.dim);
        } else if let Some(tex) = &info.image {
            let s = tex.resolution_vec2();
            let k = (area.width() / s.x).min(area.height() / s.y).min(1.0);
            let d = Rect::from_center_size(area.center(), s * k);
            p.add(egui::epaint::RectShape::filled(d, 8, Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
        } else if let Some(s) = it.snippet.as_deref() {
            let toks = &res.toks;
            let mut job = marked(s, toks, font(REG, 14.0), font(BOLD, 14.0), t.dim, t.text);
            job.wrap.max_width = area.width();
            let g = p.layout_job(job);
            p.with_clip_rect(area).galley(area.min, g, t.dim);
        } else if let Some(s) = &info.text {
            let f = if it.kind == Kind::Code { FontId::monospace(10.5) } else { font(REG, 12.0) };
            let g = p.layout(s.clone(), f, t.dim, area.width());
            let over = g.size().y > area.height();
            p.with_clip_rect(area).galley(area.min, g, t.dim);
            if over {
                // Pudar di bawah menandakan teksnya masih berlanjut.
                let bg = if t.dark { mix(t.base, Color32::from_rgb(12, 16, 32), 0.34) } else { mix(t.base, Color32::from_rgb(51, 64, 107), 0.06) };
                fade(&p, Rect::from_min_max(pos2(area.left() - 2.0, area.bottom() - 40.0), area.max + vec2(2.0, 1.0)), bg, 1.0);
            }
        } else {
            let s = area.size().min_elem().min(104.0);
            self.item_icon(&p, Rect::from_center_size(area.center(), Vec2::splat(s)), it);
        }
    }

    fn empty(&self, ui: &Ui, body: Rect, t: &Theme, res: &Results) {
        let q = res.query.trim();
        let (a, b): (String, String) = if self.filter == Filter::Inside && q.chars().count() < 3 {
            ("Ketik minimal tiga huruf".into(), "Kilat akan membaca isi Word, Excel, PowerPoint, PDF, dan file teks.".into())
        } else if self.b.shared.indexing.load(Relaxed) || res.partial {
            (if self.filter == Filter::Inside { "Membaca dokumen…" } else { "Memindai file…" }.into(), "Hasil akan muncul sendiri di sini.".into())
        } else if q.is_empty() {
            ("Belum ada yang bisa ditampilkan".into(), "Mulai mengetik untuk mencari.".into())
        } else {
            let mut short: String = q.chars().take(40).collect();
            if short.len() < q.len() {
                short.push('…');
            }
            (format!("Tidak ada yang cocok dengan “{short}”"), "Coba kata yang lebih pendek, atau tekan Tab untuk mencari di bagian lain.".into())
        };
        let c = body.center();
        ui.painter().text(c - vec2(0.0, 3.0), Align2::CENTER_BOTTOM, a, font(SEMI, 15.5), t.text);
        ui.painter().text(c + vec2(0.0, 5.0), Align2::CENTER_TOP, b, font(REG, 13.0), t.dim);
    }

    fn footer(&self, ui: &Ui, r: Rect, t: &Theme) {
        let p = ui.painter();
        let y = r.bottom() - FOOT / 2.0;
        p.hline(r.left() + 1.0..=r.right() - 1.0, r.bottom() - FOOT, Stroke::new(1.0, t.line));
        // Kanan: tombol yang berlaku untuk pilihan sekarang.
        let mut x = r.right() - 18.0;
        let mut key = |k: &str, label: &str| {
            let g = p.layout_no_wrap(label.into(), font("med", 12.0), t.dim);
            x -= g.size().x;
            p.galley(pos2(x, y - g.size().y / 2.0), g, t.dim);
            let g = p.layout_no_wrap(k.into(), font(SEMI, 11.0), t.text);
            let w = g.size().x + 12.0;
            x -= w + 6.0;
            let c = Rect::from_min_size(pos2(x, y - 10.0), vec2(w, 20.0));
            p.rect_filled(c, 6, alpha(t.text, 0.10));
            p.galley(c.center() - g.size() / 2.0, g, t.text);
            x -= 14.0;
        };
        key("Tab", "Ganti bagian");
        if let Some(it) = self.items().nth(self.sel) {
            match &it.action {
                Action::Open(_) => key("Ctrl Enter", platform::REVEAL),
                Action::Launch(_) if cfg!(windows) => key("Ctrl Shift Enter", "Sebagai admin"),
                _ => {}
            }
            key(
                "Enter",
                match (&it.action, it.kind) {
                    (Action::Copy(_), _) => "Salin",
                    (Action::Sys(_), _) => "Jalankan",
                    (Action::Url(_), Kind::Web) if !it.title.starts_with("Buka ") => "Cari",
                    _ => "Buka",
                },
            );
        }
        let (msg, col) = if let Some((m, ok, _)) = &self.toast {
            (m.clone(), if *ok { t.text } else { t.danger })
        } else if self.b.shared.indexing.load(Relaxed) {
            ("Memindai file…".into(), t.faint)
        } else {
            let n = self.b.shared.files.read().map_or(0, |f| f.len());
            let mut s = format!("{} file terindeks", crate::calc::fmt_id(n as f64));
            if let Some(r) = self.res.as_ref().filter(|r| !r.query.is_empty()) {
                s = if r.partial { "Membaca dokumen…".into() } else { format!("{} ms", format!("{:.1}", r.ms).replace('.', ",")) };
            }
            (s, t.faint)
        };
        let g = line(p, &msg, &[], font("med", 12.0), col, (x - r.left() - 24.0).max(60.0));
        p.galley(pos2(r.left() + 22.0, y - g.size().y / 2.0), g, col);
    }
}

/// Gradasi dari bening ke `bg`, dari atas ke bawah.
fn fade(p: &Painter, r: Rect, bg: Color32, a: f32) {
    let mut m = egui::Mesh::default();
    for (y, a) in [(r.top(), 0.0), (r.bottom(), a)] {
        m.colored_vertex(pos2(r.left(), y), alpha(bg, a));
        m.colored_vertex(pos2(r.right(), y), alpha(bg, a));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(Shape::mesh(m));
}

fn marked(s: &str, toks: &[String], f: FontId, strong: FontId, col: Color32, hot: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut add = |x: &str, on: bool| {
        if !x.is_empty() {
            job.append(
                x,
                0.0,
                TextFormat { font_id: if on { strong.clone() } else { f.clone() }, color: if on { hot } else { col }, ..Default::default() },
            )
        }
    };
    let mut at = 0;
    for (a, b) in matcher::highlight(s, toks) {
        let (a, b) = (a as usize, b as usize);
        if let (Some(x), Some(y)) = (s.get(at..a), s.get(a..b)) {
            add(x, false);
            add(y, true);
            at = b;
        }
    }
    add(s.get(at..).unwrap_or(""), false);
    job
}

/// Satu baris, huruf yang cocok ditebalkan, dipotong dengan elipsis.
fn line(p: &Painter, s: &str, toks: &[String], f: FontId, col: Color32, w: f32) -> Arc<Galley> {
    let clean = s.replace(['\n', '\r', '\t'], " ");
    let strong = font(BOLD, f.size);
    let mut job = marked(&clean, toks, f, strong, col, col);
    job.wrap = TextWrapping { max_width: w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

fn wrap(p: &Painter, s: &str, f: FontId, col: Color32, w: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::simple(s.into(), f, col, w);
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    p.layout_job(job)
}
