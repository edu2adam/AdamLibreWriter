#!/bin/sh
# Arma el instalador .deb (Ubuntu, Debian, Linux Mint y similares) con el ejecutable ya
# compilado. Uso: empaquetado/linux-deb.sh ejecutable salida.deb
set -eu
bin="$1"
salida="$2"
proyecto="$(cd "$(dirname "$0")/.." && pwd)"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$proyecto/Cargo.toml" | head -n 1)
# La biblioteca de C más nueva que usa el programa: con una anterior no arrancaría.
glibc=$(grep -ao 'GLIBC_2\.[0-9]*' "$bin" | sort -uV | tail -n 1 | cut -d_ -f2)

armado=$(mktemp -d)
trap 'rm -rf "$armado"' EXIT
chmod 755 "$armado"
install -Dm755 "$bin" "$armado/usr/bin/AdamLibreWriter"
install -Dm644 "$proyecto/empaquetado/adam-libre-writer.desktop" \
    "$armado/usr/share/applications/adam-libre-writer.desktop"
install -Dm644 "$proyecto/assets/icono.png" \
    "$armado/usr/share/icons/hicolor/256x256/apps/adam-libre-writer.png"
install -Dm644 "$proyecto/assets/icono.svg" \
    "$armado/usr/share/icons/hicolor/scalable/apps/adam-libre-writer.svg"
install -Dm644 "$proyecto/assets/fuentes/LICENCIA.txt" \
    "$armado/usr/share/doc/adamlibrewriter/LICENCIA-tipografia.txt"
kilobytes=$(du -sk "$armado" | cut -f1)

# Recommends se instala solo, pero si falta no impide instalar: elegir archivos.
mkdir "$armado/DEBIAN"
cat > "$armado/DEBIAN/control" <<FIN
Package: adamlibrewriter
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: edu2adam <edu2adam@users.noreply.github.com>
Installed-Size: $kilobytes
Section: text
Priority: optional
Homepage: https://github.com/edu2adam/AdamLibreWriter
Depends: libc6 (>= $glibc), libgcc-s1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libvulkan1 | libegl1
Recommends: mesa-vulkan-drivers, xdg-desktop-portal
Description: Procesador de texto
 Escribe documentos con formato, los guarda en ODT, el formato de LibreOffice
 Writer, y los exporta como PDF.
FIN
# xz: los Debian anteriores al 12 no abren la compresión que usa Ubuntu por defecto.
mkdir -p "$(dirname "$salida")"
dpkg-deb --root-owner-group -Zxz --build "$armado" "$salida" >/dev/null
