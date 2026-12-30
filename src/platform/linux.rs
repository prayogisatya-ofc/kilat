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
/// Dipasang oleh paket .deb untuk semua pengguna.
const AUTOSTART_SISTEM: &str = "/etc/xdg/autostart/kilat.desktop";

pub fn autostart() -> bool {
    match std::fs::read_to_string(autostart_file()) {
        // Berkas pengguna menimpa berkas sistem; Hidden=true berarti dimatikan.
        Ok(s) => !s.lines().any(|l| l.trim() == "Hidden=true"),
        Err(_) => Path::new(AUTOSTART_SISTEM).exists(),
    }
}
pub fn set_autostart(on: bool) -> Result<(), String> {
    let f = autostart_file();
    let write = |extra: &str| -> std::io::Result<()> {
        let exe = std::env::current_exe()?;
        let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        std::fs::create_dir_all(f.parent().unwrap_or(&f))?;
        std::fs::write(
            &f,
            format!(
                "[Desktop Entry]\nType=Application\nName=Kilat\nComment=Launcher\nExec=\"{exe}\" --latar\nX-GNOME-Autostart-enabled=true\n{extra}"
            ),
        )
    };
    let r = if on {
        write("")
    } else if Path::new(AUTOSTART_SISTEM).exists() {
        write("Hidden=true\n")
    } else {
        std::fs::remove_file(&f)
    };
    r.map_err(|e| format!("Pengaturan login gagal disimpan: {e}"))
}

// ---- Pintasan lewat pengaturan GNOME ----------------------------------------
// Di Wayland aplikasi tidak bisa memasang pintasan sendiri, dan di GNOME X11
// Alt+Space sudah dipegang menu jendela.

const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const KILAT_KEY: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/kilat/";
const WM_KEYS: &str = "org.gnome.desktop.wm.keybindings";

fn gsettings(a: &[&str]) -> Option<String> {
    let o = Command::new("gsettings").args(a).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Isi daftar seperti `['a', 'b']` atau `@as []`.
fn parse_list(s: &str) -> Vec<String> {
    let s = s.trim().trim_start_matches("@as").trim().trim_start_matches('[').trim_end_matches(']');
    s.split(',').map(|x| x.trim().trim_matches('\'').to_string()).filter(|x| !x.is_empty()).collect()
}
fn show_list(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(", "))
}

/// "Alt+Space" → "<Alt>space"
fn gnome_key(k: &str) -> Option<String> {
    let mut parts: Vec<&str> = k.split('+').map(str::trim).collect();
    let key = parts.pop().filter(|k| !k.is_empty())?;
    let mut out = String::new();
    for m in parts {
        out += match m.to_lowercase().as_str() {
            "alt" | "option" => "<Alt>",
            "ctrl" | "control" => "<Control>",
            "shift" => "<Shift>",
            "super" | "cmd" | "command" | "win" => "<Super>",
            _ => return None,
        };
    }
    out += &if key.chars().count() == 1 || key.eq_ignore_ascii_case("space") { key.to_lowercase() } else { key.to_string() };
    Some(out)
}

/// Pengaturan GNOME yang biasa memegang Alt+Space dan Super+Space.
const HOLDERS: [&str; 2] = ["activate-window-menu", "switch-input-source"];

/// Apakah desktop ini bisa diatur lewat pengaturan GNOME?
pub fn can_set_shortcut() -> bool {
    let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    ["gnome", "unity", "pop", "budgie", "zorin"].iter().any(|x| d.contains(x)) && gsettings(&["get", MEDIA_KEYS, "custom-keybindings"]).is_some()
}

fn binding() -> Option<String> {
    let l = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"])?;
    parse_list(&l).iter().any(|x| x == KILAT_KEY).then_some(())?;
    gsettings(&["get", &format!("{MEDIA_KEYS}.custom-keybinding:{KILAT_KEY}"), "binding"]).map(|b| b.trim_matches('\'').to_string())
}

/// Bagian GNOME yang sekarang memakai tombol ini.
fn holders(gk: &str) -> Vec<&'static str> {
    let has = |h: &&str| gsettings(&["get", WM_KEYS, h]).is_some_and(|l| parse_list(&l).iter().any(|x| x.eq_ignore_ascii_case(gk)));
    HOLDERS.into_iter().filter(has).collect()
}

fn saved_keys() -> PathBuf {
    crate::config::data_dir().join("pintasan-gnome.json")
}

/// Pastikan pintasan di pengaturan GNOME aktif. `Err` berisi petunjuk untuk pengguna.
///
/// Dipasang sendiri hanya sekali, dan hanya kalau tidak merebut fungsi lain:
/// Super+Space mengganti bahasa keyboard, yang tidak ada gunanya bila bahasanya cuma satu.
pub fn ensure_shortcut(key: &str) -> Result<(), String> {
    let gk = gnome_key(key).ok_or(format!("Pintasan \"{key}\" tidak dikenali. Contoh yang benar: Win+Space"))?;
    match binding() {
        Some(b) if b.eq_ignore_ascii_case(&gk) => return Ok(()),
        // Pengguna mengganti tombolnya di config.toml.
        Some(_) => return install_shortcut(key),
        None => {}
    }
    let one_layout = gsettings(&["get", "org.gnome.desktop.input-sources", "sources"]).is_none_or(|s| s.matches("('").count() <= 1);
    let free = holders(&gk).iter().all(|h| *h == "switch-input-source" && one_layout);
    if free && !saved_keys().exists() {
        return install_shortcut(key);
    }
    Err(format!("{key} belum aktif. Ketik \"pasang pintasan\", lalu Enter."))
}

pub fn install_shortcut(key: &str) -> Result<(), String> {
    if !can_set_shortcut() {
        return Err(format!("Desktop ini belum didukung. Di pengaturan keyboard, arahkan {key} ke perintah: kilat"));
    }
    let gk = gnome_key(key).ok_or(format!("Pintasan \"{key}\" tidak dikenali."))?;
    let fail = || "Pengaturan GNOME menolak perubahan pintasan.".to_string();
    // Lepaskan tombolnya dari fungsi lama, dan simpan nilainya untuk dikembalikan nanti.
    let mut saved: std::collections::BTreeMap<String, String> =
        std::fs::read(saved_keys()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for h in holders(&gk) {
        let cur = gsettings(&["get", WM_KEYS, h]).ok_or_else(fail)?;
        let rest: Vec<String> = parse_list(&cur).into_iter().filter(|x| !x.eq_ignore_ascii_case(&gk)).collect();
        saved.entry(h.into()).or_insert(cur);
        gsettings(&["set", WM_KEYS, h, &show_list(&rest)]).ok_or_else(fail)?;
    }
    let _ = std::fs::create_dir_all(crate::config::data_dir());
    let _ = std::fs::write(saved_keys(), serde_json::to_vec(&saved).unwrap_or_default());
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    let cmd = if exe.contains(' ') { format!("\"{exe}\"") } else { exe.into_owned() };
    let schema = format!("{MEDIA_KEYS}.custom-keybinding:{KILAT_KEY}");
    for (k, v) in [("name", "Kilat"), ("command", cmd.as_str()), ("binding", gk.as_str())] {
        gsettings(&["set", &schema, k, v]).ok_or_else(fail)?;
    }
    let mut list = parse_list(&gsettings(&["get", MEDIA_KEYS, "custom-keybindings"]).ok_or_else(fail)?);
    if !list.iter().any(|x| x == KILAT_KEY) {
        list.push(KILAT_KEY.into());
        gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &show_list(&list)]).ok_or_else(fail)?;
    }
    // gsettings bisa melapor sukses walau tidak ada yang tersimpan, jadi baca ulang.
    if binding().is_some_and(|b| b == gk) && holders(&gk).is_empty() { Ok(()) } else { Err(fail()) }
}

pub fn remove_shortcut() {
    if let Some(l) = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"]) {
        let mut list = parse_list(&l);
        if list.iter().any(|x| x == KILAT_KEY) {
            list.retain(|x| x != KILAT_KEY);
            gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &show_list(&list)]);
            gsettings(&["reset-recursively", &format!("{MEDIA_KEYS}.custom-keybinding:{KILAT_KEY}")]);
        }
    }
    if let Some(saved) = std::fs::read(saved_keys()).ok().and_then(|b| serde_json::from_slice::<std::collections::BTreeMap<String, String>>(&b).ok())
    {
        for (k, v) in saved {
            gsettings(&["set", WM_KEYS, &k, &v]);
        }
        // Berkas kosong menandai bahwa pengguna memang melepasnya.
        let _ = std::fs::write(saved_keys(), "{}");
    }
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

// ---- Fokus di X11 dan XWayland ------------------------------------------------
// GNOME menolak fokus jendela yang tampil lagi dengan catatan waktu lama. Jadi
// sebelum tampil, Kilat memperbarui waktunya, lalu meminta fokus sebagai
// tindakan langsung pengguna.

struct X {
    conn: x11rb::rust_connection::RustConnection,
    root: u32,
    probe: u32,
    user_time: u32,
    active: u32,
}
static X11: std::sync::Mutex<Option<X>> = std::sync::Mutex::new(None);

type XResult<T> = Result<T, Box<dyn std::error::Error>>;

fn with_x<T>(f: impl FnOnce(&X) -> XResult<T>) -> Option<T> {
    use x11rb::{connection::Connection, protocol::xproto::*, wrapper::ConnectionExt as _};
    let mut g = X11.lock().ok()?;
    if g.is_none() {
        let open = || -> XResult<X> {
            let (conn, n) = x11rb::connect(None)?;
            let root = conn.setup().roots[n].root;
            let probe = conn.generate_id()?;
            let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
            conn.create_window(0, probe, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux)?;
            let user_time = conn.intern_atom(false, b"_NET_WM_USER_TIME")?.reply()?.atom;
            let active = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
            conn.sync()?;
            Ok(X { conn, root, probe, user_time, active })
        };
        *g = open().ok();
    }
    let r = f(g.as_ref()?);
    if r.is_err() {
        // Sambungan putus: buka lagi di kesempatan berikutnya.
        *g = None;
    }
    r.ok()
}

impl X {
    /// Waktu server sekarang, diambil dari peristiwa yang kita picu sendiri.
    fn now(&self) -> XResult<u32> {
        use x11rb::{
            connection::Connection,
            protocol::{Event, xproto::*},
            wrapper::ConnectionExt as _,
        };
        self.conn.change_property8(PropMode::REPLACE, self.probe, AtomEnum::WM_NAME, AtomEnum::STRING, &[])?;
        self.conn.flush()?;
        loop {
            if let Event::PropertyNotify(e) = self.conn.wait_for_event()? {
                return Ok(e.time);
            }
        }
    }
}

fn xid(w: &winit::window::Window) -> Option<u32> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as u32),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    }
}

/// Dipanggil tepat sebelum jendela ditampilkan.
pub fn before_show(w: &winit::window::Window) {
    use x11rb::{connection::Connection, protocol::xproto::*, wrapper::ConnectionExt as _};
    let Some(id) = xid(w) else { return };
    with_x(|x| {
        let t = x.now()?;
        x.conn.change_property32(PropMode::REPLACE, id, x.user_time, AtomEnum::CARDINAL, &[t])?;
        x.conn.flush()?;
        Ok(())
    });
}

/// Minta fokus. `false` kalau jendela ini bukan jendela X11.
pub fn take_focus(w: &winit::window::Window) -> bool {
    use x11rb::{connection::Connection, protocol::xproto::*};
    let Some(id) = xid(w) else { return false };
    with_x(|x| {
        // Angka 2: permintaan langsung dari pengguna, bukan dari program.
        let e = ClientMessageEvent::new(32, id, x.active, [2, x.now()?, 0, 0, 0]);
        x.conn.send_event(false, x.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, e)?;
        x.conn.flush()?;
        Ok(())
    })
    .is_some()
}

/// Fokus menurut server, bukan menurut peristiwa terakhir yang kita terima.
pub fn focused(w: &winit::window::Window) -> Option<bool> {
    use x11rb::protocol::xproto::ConnectionExt;
    let id = xid(w)?;
    with_x(|x| Ok(x.conn.get_input_focus()?.reply()?.focus == id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pintasan_gnome() {
        assert_eq!(gnome_key("Alt+Space").as_deref(), Some("<Alt>space"));
        assert_eq!(gnome_key("Ctrl + Shift+K").as_deref(), Some("<Control><Shift>k"));
        assert_eq!(gnome_key("Win+Space").as_deref(), Some("<Super>space"));
        assert_eq!(gnome_key("Foo+K"), None);
        assert_eq!(parse_list("@as []"), Vec::<String>::new());
        let l = parse_list("['/a/', '/b/']");
        assert_eq!(l, ["/a/", "/b/"]);
        assert_eq!(show_list(&l), "['/a/', '/b/']");
    }
}
