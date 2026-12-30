fn main() {
    println!("cargo:rerun-if-changed=assets/kilat.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/kilat.ico").set("ProductName", "Kilat").set("FileDescription", "Kilat, launcher serba bisa");
        // Ikon hanya pemanis: jangan gagalkan build kalau alatnya tidak ada.
        if let Err(e) = r.compile() {
            println!("cargo:warning=ikon exe dilewati: {e}");
        }
    }
}
