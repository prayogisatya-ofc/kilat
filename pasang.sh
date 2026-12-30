#!/usr/bin/env bash
# Pasang Kilat untuk pengguna ini saja (tanpa sudo).
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

BIN=./kilat
[ -f "$BIN" ] || BIN=./target/release/kilat
[ -f "$BIN" ] || { echo "File 'kilat' tidak ditemukan. Jalankan dulu: cargo build --release"; exit 1; }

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

if [ "${XDG_SESSION_TYPE:-}" = wayland ]; then
  if [[ "${XDG_CURRENT_DESKTOP:-}" == *GNOME* ]] && command -v gsettings >/dev/null; then
    echo "Di Wayland, pintasan harus dipasang lewat pengaturan sistem."
    if tanya "Pasang Alt+Space sekarang? (Menu jendela GNOME yang memakai Alt+Space akan dilepas)"; then
      S=org.gnome.settings-daemon.plugins.media-keys
      P=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/kilat/
      L=$(gsettings get $S custom-keybindings)
      case "$L" in
        *"$P"*) ;;
        "@as []"|"[]") gsettings set $S custom-keybindings "['$P']" ;;
        *) gsettings set $S custom-keybindings "${L%]}, '$P']" ;;
      esac
      gsettings set $S.custom-keybinding:$P name Kilat
      gsettings set $S.custom-keybinding:$P command "$TUJUAN"
      gsettings set $S.custom-keybinding:$P binding '<Alt>space'
      gsettings set org.gnome.desktop.wm.keybindings activate-window-menu '[]'
      echo "Alt+Space siap dipakai."
    fi
  else
    echo "Di Wayland, buka pengaturan pintasan keyboard di desktop Anda, lalu arahkan Alt+Space ke: $TUJUAN"
  fi
fi

setsid "$TUJUAN" --latar >/dev/null 2>&1 &
echo "Kilat sudah jalan. Tekan Alt+Space, atau jalankan: $TUJUAN"
