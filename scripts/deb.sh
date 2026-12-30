#!/usr/bin/env bash
# Bungkus Kilat jadi paket .deb: scripts/deb.sh <file program> [folder hasil]
set -euo pipefail
BIN=$(readlink -f "$1")
HASIL=$(mkdir -p "${2:-dist}" && readlink -f "${2:-dist}")
cd "$(dirname "$(readlink -f "$0")")/.."
VERSI=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
chmod 755 "$T"

install -Dm755 "$BIN" "$T/usr/bin/kilat"
install -Dm644 assets/kilat.svg "$T/usr/share/icons/hicolor/scalable/apps/kilat.svg"
install -Dm644 docs/img/ikon.png "$T/usr/share/icons/hicolor/128x128/apps/kilat.png"
D="$T/usr/share/doc/kilat"
install -Dm644 LICENSE "$D/copyright"
install -m644 licenses/fonts.txt licenses/rust.txt "$D/"
gzip -9n "$D/rust.txt"
gzip -9nc CHANGELOG.md > "$D/changelog.gz"

mkdir -p "$T/usr/share/applications" "$T/etc/xdg/autostart" "$T/DEBIAN"
cat > "$T/usr/share/applications/kilat.desktop" <<'D'
[Desktop Entry]
Type=Application
Name=Kilat
Comment=Cari aplikasi, file, dan web
Comment[en]=Find apps, files, and the web
Exec=kilat
Icon=kilat
Categories=Utility;
Keywords=launcher;search;cari;
StartupNotify=false
D
cat > "$T/etc/xdg/autostart/kilat.desktop" <<'D'
[Desktop Entry]
Type=Application
Name=Kilat
Comment=Menunggu pintasan di latar belakang
Exec=kilat --latar
Icon=kilat
NoDisplay=true
X-GNOME-Autostart-enabled=true
D
echo /etc/xdg/autostart/kilat.desktop > "$T/DEBIAN/conffiles"

GLIBC=$(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1 | cut -d_ -f2)
cat > "$T/DEBIAN/control" <<D
Package: kilat
Version: $VERSI
Architecture: amd64
Maintainer: prayogisatya-ofc <95925427+prayogisatya-ofc@users.noreply.github.com>
Installed-Size: $(du -sk --exclude=DEBIAN "$T" | cut -f1)
Depends: libc6 (>= $GLIBC), libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, xdg-utils
Recommends: libglib2.0-bin
Section: utils
Priority: optional
Homepage: https://github.com/prayogisatya-ofc/kilat
Description: Launcher untuk mencari aplikasi, file, isi dokumen, dan web
 Tekan Win+Space, ketik, lalu Enter. Kilat mencari aplikasi, file, kalimat
 di dalam dokumen, dan bookmark, serta menghitung dan membuka situs web.
D
dpkg-deb --build --root-owner-group -Zxz "$T" "$HASIL/kilat_${VERSI}_amd64.deb"
