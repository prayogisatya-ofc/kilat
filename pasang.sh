#!/usr/bin/env bash
# Pasang Kilat untuk pengguna ini saja (tanpa sudo).
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

BIN=./kilat
if [ ! -f "$BIN" ]; then
  # Dijalankan dari kode sumber: belum ada program jadinya.
  if ! command -v cargo >/dev/null; then
    echo "Ini folder kode sumber, jadi Kilat perlu dikompilasi dan butuh Rust (https://rustup.rs)."
    echo "Lebih mudah: unduh versi jadi di https://github.com/prayogisatya-ofc/kilat/releases/latest"
    exit 1
  fi
  echo "Mengompilasi Kilat, tunggu beberapa menit..."
  cargo build --release
  BIN=./target/release/kilat
fi

DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
TUJUAN="$HOME/.local/bin/kilat"

"$BIN" --keluar || true
sleep 0.3
install -Dm755 "$BIN" "$TUJUAN"
install -Dm644 assets/kilat.svg "$DATA/icons/hicolor/scalable/apps/kilat.svg"
mkdir -p "$DATA/applications"
cat > "$DATA/applications/kilat.desktop" <<D
[Desktop Entry]
Type=Application
Name=Kilat
Comment=Cari aplikasi, file, dan web
Exec="$TUJUAN"
Icon=kilat
Categories=Utility;
Keywords=launcher;search;cari;
D
echo "Terpasang di $TUJUAN"

tanya() { read -rp "$1 [y/T] " j </dev/tty || j=t; [[ "$j" =~ ^[Yy]$ ]]; }

if tanya "Jalankan Kilat otomatis saat login?"; then
  A="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
  mkdir -p "$A"
  printf '[Desktop Entry]\nType=Application\nName=Kilat\nExec="%s" --latar\nX-GNOME-Autostart-enabled=true\n' "$TUJUAN" > "$A/kilat.desktop"
fi

setsid "$TUJUAN" --latar >/dev/null 2>&1 &
echo "Kilat sudah jalan. Tekan Win+Space, atau jalankan: $TUJUAN"
