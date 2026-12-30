use crate::model::{Launch, Sys};
use eframe::egui::ColorImage;
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, Registry::*, Shutdown::LockWorkStation, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};

pub const REVEAL: &str = "Tampilkan di Explorer";
const NO_WINDOW: u32 = 0x0800_0000;

pub struct Com;
pub fn com_init() -> Com {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    Com
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn shell(verb: PCWSTR, target: &str) -> Result<(), String> {
    let t = HSTRING::from(target);
    // ShellExecute perlu COM; utas UI sudah menyiapkannya lewat winit.
    let r = unsafe { ShellExecuteW(None, verb, &t, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    match r.0 as isize {
        33.. => Ok(()),
        2 | 3 => Err("Target tidak ditemukan. Mungkin sudah dipindah atau dihapus.".into()),
        5 => Err("Dibatalkan, atau akses ditolak.".into()),
        31 => Err("Belum ada aplikasi untuk membuka file ini.".into()),
        n => Err(format!("Windows gagal membukanya (kode {n}).")),
    }
}

pub fn launch(l: &Launch, admin: bool) -> Result<(), String> {
    let verb = if admin { w!("runas") } else { PCWSTR::null() };
    match l {
        Launch::Path(p) => shell(verb, &p.to_string_lossy()),
        Launch::Store(id) => shell(PCWSTR::null(), &format!("shell:AppsFolder\\{id}")),
        Launch::Exec { .. } => Err("Jenis aplikasi ini hanya ada di Linux.".into()),
    }
}
pub fn open(p: &Path) -> Result<(), String> {
    shell(PCWSTR::null(), &p.to_string_lossy())
}
pub fn open_url(u: &str) -> Result<(), String> {
    shell(PCWSTR::null(), u)
}
pub fn reveal(p: &Path) -> Result<(), String> {
    Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn system(s: Sys) -> Result<(), String> {
    let run = |p: &str, a: &[&str]| Command::new(p).args(a).creation_flags(NO_WINDOW).spawn().map(|_| ()).map_err(|e| e.to_string());
    match s {
        Sys::Lock => unsafe { LockWorkStation() }.map_err(|e| e.message()),
        Sys::Sleep => run("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"]),
        Sys::Restart => run("shutdown.exe", &["/r", "/t", "0"]),
        Sys::Shutdown => run("shutdown.exe", &["/s", "/t", "0"]),
        Sys::Logout => run("shutdown.exe", &["/l"]),
        _ => Ok(()),
    }
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Kilat"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}
pub fn set_autostart(on: bool) -> Result<(), String> {
    let r = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let v: Vec<u16> = format!("\"{}\" --latar\0", exe.display()).encode_utf16().collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Kilat"), REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Kilat")) }
    };
    r.ok().map_err(|e| format!("Pengaturan login gagal disimpan: {}", e.message()))
}

pub fn dark_mode() -> Option<bool> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as _),
            Some(&mut n),
        )
        .ok()
        .ok()?;
    }
    Some(v == 0)
}

pub fn composited() -> bool {
    true
}

pub fn default_roots() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = dirs::home_dir().into_iter().collect();
    let sys = std::env::var("SystemDrive").unwrap_or("C:".into()).to_uppercase();
    for c in b'A'..=b'Z' {
        let d = format!("{}:\\", c as char);
        // Hanya drive tetap: flashdisk dan drive jaringan bisa lambat.
        if !d.starts_with(&sys) && unsafe { windows_drive_type(&d) } == 3 {
            v.push(d.into());
        }
    }
    v
}
unsafe fn windows_drive_type(d: &str) -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(p: *const u16) -> u32;
    }
    unsafe { GetDriveTypeW(HSTRING::from(d).as_ptr()) }
}

/// Ikon persis seperti yang tampil di Explorer, untuk file, pintasan, atau aplikasi Store.
pub fn shell_icon(target: &str, px: i32) -> Option<ColorImage> {
    from_shell_item(target, px).or_else(|| from_file_info(target)).map(trim)
}

/// Ikon lama kadang hanya menempati satu sudut kanvas besar. Potong sisanya.
fn trim(i: ColorImage) -> ColorImage {
    let [w, h] = i.resolution();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (n, _) in i.pixels().iter().enumerate().filter(|p| p.1.a() > 8) {
        let (x, y) = (n % w, n / w);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    if x1 <= x0 || (x1 - x0).max(y1 - y0) * 10 > w.max(h) * 7 {
        return i;
    }
    let mut v = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        v.extend_from_slice(&i.pixels()[y * w + x0..y * w + x1]);
    }
    ColorImage::new([x1 - x0, y1 - y0], v)
}

fn from_shell_item(target: &str, px: i32) -> Option<ColorImage> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let hb = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY | SIIGBF_RESIZETOFIT).ok()?;
        let mut bm = BITMAP::default();
        GetObjectW(hb.into(), size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _));
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        let mut out = None;
        if w > 0 && h > 0 && w <= 1024 && h <= 1024 {
            let mut bi = header(w, h);
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let n = GetDIBits(dc, hb, 0, h as u32, Some(buf.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            // Kosong semua berarti sistem tidak punya ikonnya dalam bentuk ini.
            if n > 0 && buf.chunks_exact(4).any(|p| p[3] != 0) {
                for p in buf.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                out = Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], &buf));
            }
        }
        let _ = DeleteObject(hb.into());
        out
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negatif: baris pertama di atas.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Cadangan: ikon 32 piksel klasik, digambar di atas hitam dan putih untuk mendapat transparansinya.
fn from_file_info(target: &str) -> Option<ColorImage> {
    const N: i32 = 32;
    unsafe {
        let mut fi = SHFILEINFOW::default();
        SHGetFileInfoW(&HSTRING::from(target), Default::default(), Some(&mut fi), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if fi.hIcon.is_invalid() {
            return None;
        }
        let draw = |bg: u8| -> Option<Vec<u8>> {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let r = CreateDIBSection(Some(dc), &header(N, N), DIB_RGB_COLORS, &mut bits, None, 0).ok().filter(|_| !bits.is_null()).map(|bm| {
                let old = SelectObject(dc, bm.into());
                let len = (N * N * 4) as usize;
                std::ptr::write_bytes(bits as *mut u8, bg, len);
                let _ = DrawIconEx(dc, 0, 0, fi.hIcon, N, N, 0, None, DI_NORMAL);
                let _ = GdiFlush();
                let v = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
                SelectObject(dc, old);
                let _ = DeleteObject(bm.into());
                v
            });
            let _ = DeleteDC(dc);
            r
        };
        let (b, w) = (draw(0), draw(255));
        let _ = DestroyIcon(fi.hIcon);
        let (b, w) = (b?, w?);
        let mut px = vec![0u8; b.len()];
        for ((o, b), w) in px.chunks_exact_mut(4).zip(b.chunks_exact(4)).zip(w.chunks_exact(4)) {
            let a = 255 - w[1].saturating_sub(b[1]);
            o.copy_from_slice(&[b[2].min(a), b[1].min(a), b[0].min(a), a]);
        }
        px.chunks_exact(4).any(|p| p[3] != 0).then(|| ColorImage::from_rgba_premultiplied([N as usize; 2], &px))
    }
}

/// Sembunyikan dari taskbar dan Alt+Tab. Diulang tiap kali dibuka karena Windows melupakannya.
fn off_taskbar(w: &winit::window::Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
        let h = HWND(h.hwnd.get() as _);
        unsafe {
            let s = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (s | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize));
        }
    }
}

// ---- Satu proses saja -------------------------------------------------------
// Dua "event" bernama: satu untuk buka/tutup, satu untuk keluar.

fn event_name(cmd: &str) -> HSTRING {
    HSTRING::from(format!("Local\\kilat-{cmd}"))
}

pub fn signal(cmd: &str) -> bool {
    unsafe {
        let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, &event_name(cmd)) else { return false };
        // Izinkan proses yang sudah jalan mengambil fokus.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let ok = SetEvent(h).is_ok();
        let _ = CloseHandle(h);
        ok
    }
}

pub fn listen(f: impl Fn(&str) + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let names = ["toggle", "quit"];
        let hs: Vec<HANDLE> = names.iter().filter_map(|n| CreateEventW(None, false, false, &event_name(n)).ok()).collect();
        if hs.len() != names.len() {
            return;
        }
        loop {
            let r = WaitForMultipleObjects(&hs, false, INFINITE).0 as usize;
            match names.get(r) {
                Some(n) => f(n),
                None => return,
            }
        }
    });
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

pub fn cleanup() {}

pub fn before_show(w: &winit::window::Window) {
    off_taskbar(w);
}
pub fn take_focus(_: &winit::window::Window) -> bool {
    false
}
pub fn focused(_: &winit::window::Window) -> Option<bool> {
    None
}

pub fn can_set_shortcut() -> bool {
    false
}
pub fn ensure_shortcut(_: &str) -> Result<(), String> {
    Ok(())
}
pub fn install_shortcut(_: &str) -> Result<(), String> {
    Err("Di Windows, ganti pintasan lewat Pengaturan Kilat.".into())
}
pub fn remove_shortcut() {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ikon_ada_warnanya() {
        let _c = com_init();
        for f in [r"C:\windows\system32\notepad.exe", r"C:\windows\regedit.exe"] {
            let i = shell_icon(f, 96).expect(f);
            let warna = i.pixels().iter().filter(|p| p.a() > 0 && (p.r() > 20 || p.g() > 20 || p.b() > 20)).count();
            assert!(warna > 50, "{f}: {warna}");
        }
        assert!(shell_icon(r"C:\tidak\ada.exe", 96).is_none());
    }
    #[test]
    fn autostart_bolak_balik() {
        // Jangan sentuh setelan orang yang memang memakai Kilat.
        if autostart() {
            return;
        }
        set_autostart(true).unwrap();
        assert!(autostart());
        set_autostart(false).unwrap();
        assert!(!autostart());
    }
}
