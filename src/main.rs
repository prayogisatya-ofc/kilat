#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod apps;
mod bookmarks;
mod calc;
mod config;
mod content;
mod engine;
mod files;
mod icons;
mod matcher;
mod model;
mod platform;
mod preview;
mod theme;
mod ui;
mod usage;
mod web;

use eframe::egui;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering::SeqCst},
};

const HELP: &str = "Kilat, launcher untuk Linux dan Windows

  kilat            Buka Kilat (atau tutup, kalau sedang terbuka)
  kilat --latar    Jalan di latar belakang, menunggu pintasan
  kilat --keluar   Hentikan Kilat yang sedang jalan
  kilat --pasang-pintasan   Pasang pintasan di pengaturan GNOME (Linux)
  kilat --lepas-pintasan    Kembalikan pengaturan pintasan GNOME (Linux)
  kilat --uji KATA Cari sekali dari terminal, tanpa jendela
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--help") || has("-h") {
        println!("{HELP}");
        return;
    }
    if has("--version") {
        println!("kilat {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if has("--keluar") {
        platform::signal("quit");
        return;
    }
    if has("--pasang-pintasan") {
        let key = config::load().0.pintasan;
        match platform::install_shortcut(&key) {
            Ok(()) => println!("{key} siap dipakai."),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if has("--lepas-pintasan") {
        platform::remove_shortcut();
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--uji") {
        return bench(&args[i + 1..].join(" "));
    }
    // Kilat yang sudah jalan cukup dimunculkan.
    let background = has("--latar");
    if platform::signal(if background { "ping" } else { "toggle" }) {
        return;
    }
    if let Err(e) = gui(background) {
        eprintln!("Kilat gagal membuka jendela: {e}");
        std::process::exit(1);
    }
}

fn gui(background: bool) -> eframe::Result {
    let (cfg, mut notice) = config::load();
    let wayland = !cfg!(windows) && std::env::var_os("WAYLAND_DISPLAY").is_some();
    // Lewat XWayland, jendela bisa disembunyikan dan ditempatkan. Wayland asli hanya cadangan.
    let x11 = !cfg!(windows) && std::env::var_os("DISPLAY").is_some();
    let oneshot = wayland && !x11;
    let flat = !cfg.transparan || (!oneshot && !platform::composited());
    let signal = Arc::new(AtomicU8::new(0));

    let hotkey = cfg.pintasan.clone();
    // Pintasan yang dipasang di pengaturan sistem memanggil `kilat` sendiri.
    let shortcut = if platform::can_set_shortcut() {
        platform::ensure_shortcut(&hotkey).map(|_| None)
    } else if wayland {
        Err(format!("Di Wayland, arahkan {hotkey} ke perintah kilat di pengaturan keyboard."))
    } else {
        register(&hotkey).map(Some)
    };
    let manager = shortcut.unwrap_or_else(|e| {
        notice = Some(e);
        None
    });

    let visible = !background || oneshot;
    let mut vp = egui::ViewportBuilder::default()
        .with_title("Kilat")
        .with_app_id("kilat")
        .with_inner_size(ui::window_size(flat))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(!flat)
        .with_always_on_top()
        .with_taskbar(false)
        .with_visible(false)
        .with_active(visible)
        .with_window_type(egui::X11WindowType::Utility);
    vp.icon = app_icon();
    let opts = eframe::NativeOptions {
        viewport: vp,
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        #[cfg(target_os = "linux")]
        event_loop_builder: x11.then(|| {
            Box::new(|b: &mut winit::event_loop::EventLoopBuilder<eframe::UserEvent>| {
                use winit::platform::x11::EventLoopBuilderExtX11;
                b.with_x11();
            }) as _
        }),
        ..Default::default()
    };
    eframe::run_native(
        "Kilat",
        opts,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let shared = engine::Shared::start(cfg, ctx.clone());
            let (s, c) = (signal.clone(), ctx.clone());
            platform::listen(move |cmd| {
                match cmd {
                    "quit" => s.fetch_or(ui::QUIT, SeqCst),
                    "toggle" => s.fetch_or(ui::TOGGLE, SeqCst),
                    _ => return,
                };
                c.request_repaint();
            });
            let (s, c) = (signal.clone(), ctx.clone());
            global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(move |e: global_hotkey::GlobalHotKeyEvent| {
                if e.state == global_hotkey::HotKeyState::Pressed {
                    s.fetch_or(ui::TOGGLE, SeqCst);
                    c.request_repaint();
                }
            }));
            if visible {
                signal.fetch_or(ui::TOGGLE, SeqCst);
            }
            Ok(Box::new(ui::App::new(&ctx, ui::Boot { shared, signal, visible: false, oneshot, flat, notice, _keep: manager })))
        }),
    )
}

use config::DEFAULT_KEY;

fn register(key: &str) -> Result<global_hotkey::GlobalHotKeyManager, String> {
    // Pustakanya hanya mengenal "Super" untuk tombol Windows.
    let norm = key.split('+').map(|k| if k.trim().eq_ignore_ascii_case("win") { "Super" } else { k.trim() }).collect::<Vec<_>>().join("+");
    let hk: global_hotkey::hotkey::HotKey =
        norm.parse().map_err(|_| format!("Pintasan \"{key}\" tidak dikenali. Contoh yang benar: {DEFAULT_KEY}"))?;
    let m = global_hotkey::GlobalHotKeyManager::new().map_err(|e| format!("Pintasan tidak bisa dipasang: {e}"))?;
    m.register(hk).map_err(|_| format!("{key} sudah dipakai aplikasi lain. Ganti di Pengaturan Kilat."))?;
    Ok(m)
}

fn app_icon() -> Option<Arc<egui::IconData>> {
    let i = image::load_from_memory(include_bytes!("../assets/kilat.png")).ok()?.to_rgba8();
    Some(Arc::new(egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }))
}

/// Pencarian sekali jalan, untuk mengukur kecepatan dan memeriksa hasil.
fn bench(q: &str) {
    use std::time::{Duration, Instant};
    let t = Instant::now();
    let s = engine::Shared::start(config::load().0, egui::Context::default());
    s.reindex(|| {});
    while s.indexing.load(SeqCst) {
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("{} file dipindai dalam {} ms (total {} ms)", s.files.read().unwrap().len(), files::LAST_SCAN_MS.load(SeqCst), t.elapsed().as_millis());
    for (n, f) in [("Semua", model::Filter::All), ("Isi", model::Filter::Inside)] {
        s.query(q, f);
        let r = loop {
            match s.results.lock().unwrap().take() {
                Some(r) if !r.partial => break r,
                _ => std::thread::sleep(Duration::from_micros(200)),
            }
        };
        println!("\n== {n}: {:.2} ms", r.ms);
        for g in r.groups {
            println!("[{}]", g.title);
            for i in g.items.iter().take(8) {
                println!("  {:6.1}  {}  ({})", i.score, i.title, i.snippet.as_deref().unwrap_or(&i.sub));
            }
        }
    }
}
