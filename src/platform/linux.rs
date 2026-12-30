use crate::model::{Launch, Sys};
use std::{
    io::{Read, Write},
    os::unix::{
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const REVEAL: &str = "Tampilkan di folder";

/// Jalankan lepas dari Kilat: grup proses sendiri, tanpa ikut menulis ke terminal.
fn spawn(mut c: Command) -> Result<(), String> {
    let name = c.get_program().to_string_lossy().into_owned();
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    let mut ch = c.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("Program \"{name}\" tidak ditemukan."),
        _ => format!("\"{name}\" gagal dijalankan: {e}"),
    })?;
    // Tunggu di latar belakang supaya tidak jadi proses zombie.
    std::thread::spawn(move || ch.wait());
    Ok(())
}

pub fn launch(l: &Launch, _admin: bool) -> Result<(), String> {
    let Launch::Exec { argv, dir, terminal } = l else { return Err("Jenis aplikasi ini hanya ada di Windows.".into()) };
    let mut full: Vec<String> = vec![];
    if *terminal {
        full = terminal_cmd().ok_or("Aplikasi ini perlu terminal, tapi terminalnya tidak ditemukan.")?;
    }
    full.extend(argv.iter().cloned());
    let mut c = Command::new(&full[0]);
    c.args(&full[1..]);
    c.current_dir(dir.clone().filter(|d| d.is_dir()).or_else(dirs::home_dir).unwrap_or("/".into()));
    spawn(c)
}

fn terminal_cmd() -> Option<Vec<String>> {
    let list = [
        ("xdg-terminal-exec", ""),
        ("gnome-terminal", "--"),
        ("ptyxis", "--"),
        ("kgx", "--"),
        ("konsole", "-e"),
        ("xfce4-terminal", "-x"),
        ("alacritty", "-e"),
        ("kitty", ""),
        ("foot", ""),
        ("ghostty", "-e"),
        ("wezterm", "-e"),
        ("tilix", "-e"),
        ("x-terminal-emulator", "-e"),
        ("xterm", "-e"),
    ];
    let (p, a) = list.into_iter().find(|t| crate::apps::linux::in_path(t.0))?;
    Some([p, a].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect())
}

pub fn open(p: &Path) -> Result<(), String> {
    open::that_detached(p).map_err(|_| "Belum ada aplikasi untuk membuka file ini.".into())
}
pub fn open_url(u: &str) -> Result<(), String> {
    open::that_detached(u).map_err(|_| "Browser tidak ditemukan.".into())
}

pub fn reveal(p: &Path) -> Result<(), String> {
    // Pengelola file modern bisa langsung menyorot filenya.
    let mut uri = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => uri.push(b as char),
            _ => uri += &format!("%{b:02X}"),
        }
    }
    let ok = Command::new("dbus-send")
        .args(["--session", "--print-reply", "--reply-timeout=1500", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1"])
        .args(["org.freedesktop.FileManager1.ShowItems", &format!("array:string:{uri}"), "string:"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok { Ok(()) } else { open(p.parent().unwrap_or(p)) }
}

pub fn system(s: Sys) -> Result<(), String> {
    let run = |a: &[&str]| {
        let mut c = Command::new(a[0]);
        c.args(&a[1..]);
        spawn(c)
    };
    let has = crate::apps::linux::in_path;
    match s {
        Sys::Lock => run(&["loginctl", "lock-session"]),
        Sys::Sleep => run(&["systemctl", "suspend"]),
        Sys::Restart => run(&["systemctl", "reboot"]),
        Sys::Shutdown => run(&["systemctl", "poweroff"]),
        Sys::Logout => {
            let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
            if d.contains("GNOME") && has("gnome-session-quit") {
                run(&["gnome-session-quit", "--logout", "--no-prompt"])
            } else if d.contains("KDE") && has("qdbus6") {
                run(&["qdbus6", "org.kde.Shutdown", "/Shutdown", "logout"])
            } else if d.contains("XFCE") && has("xfce4-session-logout") {
                run(&["xfce4-session-logout", "--logout"])
            } else {
                let id = std::env::var("XDG_SESSION_ID").map_err(|_| "Sesi ini tidak bisa dikeluarkan dari sini.")?;
                run(&["loginctl", "terminate-session", &id])
            }
        }
        _ => Ok(()),
    }
}

fn autostart_file() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("autostart/kilat.desktop")
}
pub fn autostart() -> bool {
    autostart_file().exists()
}
pub fn set_autostart(on: bool) -> Result<(), String> {
    let f = autostart_file();
    let r = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        std::fs::create_dir_all(f.parent().unwrap_or(&f)).and_then(|_| {
            std::fs::write(
                &f,
                format!("[Desktop Entry]\nType=Application\nName=Kilat\nComment=Launcher\nExec=\"{exe}\" --latar\nX-GNOME-Autostart-enabled=true\n"),
            )
        })
    } else {
        std::fs::remove_file(&f)
    };
    r.map_err(|e| format!("Pengaturan login gagal disimpan: {e}"))
}

pub fn dark_mode() -> Option<bool> {
    let o = Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout);
    if s.contains("prefer-dark") {
        Some(true)
    } else if s.contains("prefer-light") || s.contains("default") {
        Some(false)
    } else {
        None
    }
}

/// Tanpa compositor, jendela transparan tampil hitam.
pub fn composited() -> bool {
    use x11rb::protocol::xproto::ConnectionExt;
    (|| {
        let (c, screen) = x11rb::connect(None).ok()?;
        let a = c.intern_atom(false, format!("_NET_WM_CM_S{screen}").as_bytes()).ok()?.reply().ok()?.atom;
        Some(c.get_selection_owner(a).ok()?.reply().ok()?.owner != 0)
    })()
    .unwrap_or(true)
}

pub fn default_roots() -> Vec<PathBuf> {
    dirs::home_dir().into_iter().collect()
}

// ---- Satu proses saja -------------------------------------------------------

fn sock() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|_| std::env::var_os("KILAT_HOME").is_none()) {
        Some(d) => PathBuf::from(d).join("kilat.sock"),
        None => crate::config::data_dir().join("kilat.sock"),
    }
}

/// Kirim perintah ke Kilat yang sudah jalan. `false` kalau belum ada.
pub fn signal(cmd: &str) -> bool {
    UnixStream::connect(sock()).is_ok_and(|mut s| s.write_all(cmd.as_bytes()).is_ok())
}

pub fn listen(f: impl Fn(&str) + Send + 'static) {
    let p = sock();
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
    let _ = std::fs::remove_file(&p);
    if let Ok(l) = UnixListener::bind(&p) {
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(300)));
                let mut b = [0u8; 16];
                if let Ok(n) = s.read(&mut b) {
                    f(std::str::from_utf8(&b[..n]).unwrap_or(""));
                }
            }
        });
    }
}

/// Posisi kursor di layar, untuk memilih monitor.
pub fn cursor() -> Option<(i32, i32)> {
    use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
    let (c, s) = x11rb::connect(None).ok()?;
    let q = c.query_pointer(c.setup().roots[s].root).ok()?.reply().ok()?;
    Some((q.root_x as i32, q.root_y as i32))
}

pub fn cleanup() {
    let _ = std::fs::remove_file(sock());
}
