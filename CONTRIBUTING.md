# Berkontribusi ke Kilat

Terima kasih sudah mau membantu. Laporan bug, ide, perbaikan dokumentasi, dan kode semuanya diterima. Issue dan pull request boleh ditulis dalam bahasa Indonesia atau Inggris.

Yang paling dibutuhkan sekarang: orang yang mencoba Kilat di Windows asli dan di KDE Plasma.

## Melaporkan bug atau mengusulkan fitur

Buka [issue baru](https://github.com/prayogisatya-ofc/kilat/issues/new/choose) dan isi formulirnya. Screenshot Kilat bisa memuat nama file pribadi, jadi periksa dulu sebelum dikirim. Untuk celah keamanan, ikuti [SECURITY.md](SECURITY.md), jangan lewat issue publik.

## Mengirim kode

1. Untuk perubahan besar, buka issue dulu supaya arahnya bisa dibahas sebelum Anda mulai.
2. Fork repo ini, lalu buat branch dari `main`.
3. Siapkan proyek sesuai bagian [Pengembangan](README.md#pengembangan) di README.
4. Buat perubahan. Satu pull request untuk satu hal. Tambahkan tes kalau mengubah pencocokan, kalkulator, atau pembacaan file.
5. Jalankan `cargo fmt` dan `cargo test`, lalu coba perubahannya di aplikasi.
6. Buka pull request dan jelaskan apa yang berubah serta cara mencobanya. Sertakan screenshot kalau tampilannya berubah.

Untuk mencoba tanpa mengubah setelan Kilat yang Anda pakai sehari-hari, arahkan `KILAT_HOME` ke folder kosong: `KILAT_HOME=/tmp/kilat cargo run`.

## Susunan kode

| Lokasi | Isi |
| --- | --- |
| `src/matcher.rs` | Pencocokan dan penilaian teks |
| `src/files.rs` | Pemindaian paralel dan indeks nama file |
| `src/content.rs` | Membaca isi dokumen |
| `src/apps.rs`, `bookmarks.rs`, `web.rs`, `calc.rs` | Sumber hasil lainnya |
| `src/engine.rs` | Menjalankan pencarian di latar dan menyusun hasil |
| `src/ui.rs`, `theme.rs` | Tampilan |
| `src/platform/` | Bagian khusus Linux dan Windows |
| `licenses/` | Lisensi font dan library yang disertakan |

## Yang perlu dijaga

- Tidak ada yang dikirim ke internet tanpa tindakan pengguna: tanpa telemetri dan tanpa saran pencarian otomatis.
- Pekerjaan berat berjalan di utas lain. Mengetik tidak boleh tersendat.
- Perintah yang memutus pekerjaan, seperti mematikan komputer, selalu minta Enter dua kali.

## Menambah dependensi atau aset

- Setelah dependensi berubah, jalankan `node scripts/licenses.mjs` dan commit hasilnya. Kalau skrip melaporkan paket tanpa teks lisensi, tambahkan teks dari sumber aslinya ke `scripts/license-texts`.
- Font dan gambar harus boleh disebarluaskan. Cantumkan sumber dan lisensinya di pull request.

## Lisensi kontribusi

Dengan mengirim kontribusi, Anda setuju kontribusi itu dirilis dengan [lisensi MIT](LICENSE).
