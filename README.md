<img src="docs/img/ikon.png" width="72" alt="" />

# Kilat

Satu kolom untuk mencari semuanya: aplikasi, file, isi dokumen, dan web. Tekan **Win+Space** di Linux atau **Alt+Space** di Windows, ketik, lalu Enter.

_Kilat is a fast, native launcher for Windows and Linux, written in Rust. It finds apps, files, text inside documents, and bookmarks, and searches the web. No account, no telemetry. The interface is in Indonesian._

![Hasil pencarian Kilat dengan pratinjau dokumen](docs/screenshot.png)

> **Status 0.1.x.** Sudah diuji di Linux, dengan GNOME di X11 dan Wayland. Versi Windows baru diuji lewat Wine, belum di Windows 10 atau 11 asli. Kalau ada yang aneh, [laporkan di Issues](https://github.com/prayogisatya-ofc/kilat/issues/new/choose).

## Fitur

- Aplikasi ketemu walau disingkat (`vsc`) atau salah ketik (`firfox`)
- File dan folder di folder pengguna, dengan pratinjau teks dan gambar
- Kalimat di dalam Word, Excel, PowerPoint, PDF, dan file teks
- Alamat web langsung terbuka, dan `yt lofi` langsung mencari di YouTube
- Bookmark Chrome, Edge, Brave, Vivaldi, Opera, dan Firefox
- Kalkulator dan konversi satuan: `1.500.000 * 11%`, `10 km ke mil`
- Perintah komputer: kunci layar, tidurkan, mulai ulang, matikan
- Warna mengikuti langit sesuai jam, dengan tema gelap dan terang
- Yang diketik tidak dikirim ke internet sampai Anda memilih hasil web

| Isi dokumen | Kalkulator |
| --- | --- |
| ![Pencarian isi dokumen](docs/img/isi-dokumen.png) | ![Kalkulator](docs/img/kalkulator.png) |

## Unduh

Ambil versi terbaru di halaman [Releases](https://github.com/prayogisatya-ofc/kilat/releases).

| Sistem | File | Cara pasang |
| --- | --- | --- |
| Windows 10/11 | `kilat-x.y.z-windows-x86_64.zip` | Ekstrak ke folder yang tetap, lalu klik dua kali `kilat.exe` |
| Ubuntu, Zorin, Mint, Debian | `kilat_x.y.z_amd64.deb` | Klik dua kali, atau `sudo apt install ./nama-file.deb` |
| Linux lain | `kilat-x.y.z-linux-x86_64.tar.gz` | Ekstrak, lalu jalankan `./pasang.sh` (tanpa sudo) |

Setelah memasang `.deb`, buka Kilat sekali dari menu aplikasi. Selanjutnya Kilat jalan otomatis saat login.

**GNOME (Ubuntu, Zorin, Debian):** Kilat memasang Win+Space sendiri saat pertama dibuka. Tombol itu aslinya mengganti bahasa keyboard. Kalau Anda memakai lebih dari satu bahasa, Kilat tidak mengambilnya; ketik `pasang pintasan` lalu Enter bila tetap mau, atau pilih tombol lain di pengaturan. `kilat --lepas-pintasan` mengembalikan semuanya.

**Desktop lain di Wayland:** arahkan pintasan keyboard sistem ke perintah `kilat`.

**Windows:** aplikasinya belum ditandatangani, jadi SmartScreen bisa memberi peringatan. Supaya jalan otomatis, ketik `jalankan kilat saat login` di Kilat.

## Tombol

| Tombol | Fungsi |
| --- | --- |
| `Enter` | Buka |
| `Ctrl+Enter` | Tampilkan file di foldernya |
| `Ctrl+Shift+Enter` | Jalankan sebagai admin (Windows) |
| `Tab` `Shift+Tab` | Ganti bagian: Semua, Aplikasi, Dokumen, Media, Folder, Isi dokumen, Web |
| `Ctrl+C` | Salin lokasi file, alamat web, atau hasil hitungan |
| `Alt+1` sampai `Alt+9` | Buka hasil ke-1 sampai ke-9 |
| `Esc` | Hapus ketikan, lalu tutup |

## Pengaturan

Ketik `pengaturan kilat` untuk membuka `config.toml`. Isinya sudah diberi penjelasan: pintasan, tema, warna langit, folder yang dicari dan dilewati, mesin pencari, dan awalan situs seperti `yt`.

Kalau di Windows sekeliling jendela tampak hitam, ubah `transparan` menjadi `false`, lalu jalankan ulang Kilat.

| | Linux | Windows |
| --- | --- | --- |
| Pengaturan | `~/.config/kilat` | `%APPDATA%\kilat` |
| Indeks dan riwayat pemakaian | `~/.local/share/kilat` | `%LOCALAPPDATA%\kilat` |

## Pengembangan

Perlu [Rust](https://rustup.rs) 1.95 atau lebih baru dan kompiler C untuk SQLite: `build-essential` di Ubuntu, atau Visual Studio Build Tools di Windows.

```sh
cargo run                    # jalankan
cargo test                   # tes
cargo build --release        # hasilnya di target/release
scripts/deb.sh target/release/kilat   # paket .deb di folder dist
cargo run --release -- --uji "laporan"   # cari sekali dari terminal, lengkap dengan waktunya
```

## Berkontribusi

Laporan bug, ide, dan pull request diterima. Baca [CONTRIBUTING.md](CONTRIBUTING.md) untuk memulai, dan [SECURITY.md](SECURITY.md) untuk melaporkan celah keamanan.

## Membuat rilis

1. Naikkan `version` di `Cargo.toml`, jalankan `cargo check`, dan tulis perubahannya di [CHANGELOG.md](CHANGELOG.md).
2. Kalau dependensi berubah, jalankan `node scripts/licenses.mjs`.
3. Commit, lalu buat tag:

```sh
git tag v0.1.2
git push origin main v0.1.2
```

GitHub Actions membangun versi Windows dan Linux, lalu membuat **draft** di halaman Releases. Periksa filenya, lalu klik **Publish release**.

## Lisensi

Kode Kilat berlisensi [MIT](LICENSE). Font Plus Jakarta Sans (SIL OFL 1.1) dan ikon Phosphor (MIT) punya lisensi sendiri di [licenses/fonts.txt](licenses/fonts.txt). Lisensi library lain ada di [licenses/rust.txt](licenses/rust.txt).

Dibuat dengan [egui](https://github.com/emilk/egui), [Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans), dan [Phosphor Icons](https://phosphoricons.com).
