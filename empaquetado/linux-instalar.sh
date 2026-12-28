#!/bin/sh
# Instala el programa para el usuario actual (en ~/.local), con su entrada en el menú.
# En Ubuntu, Debian y similares conviene el paquete .deb.
# Uso: empaquetado/linux-instalar.sh [ruta-del-ejecutable]
#      empaquetado/linux-instalar.sh --quitar
set -eu
data="${XDG_DATA_HOME:-$HOME/.local/share}"
if [ "${1:-}" = "--quitar" ]; then
    rm -f "$HOME/.local/bin/AdamLibreWriter" \
        "$data/icons/hicolor/256x256/apps/adam-libre-writer.png" \
        "$data/applications/adam-libre-writer.desktop"
    update-desktop-database "$data/applications" 2>/dev/null || true
    echo "Desinstalado. Tus documentos y preferencias no se borraron."
    exit 0
fi
here="$(cd "$(dirname "$0")" && pwd)"
# En el paquete descargado el ejecutable está al lado; en el proyecto, en target/release.
bin="$here/../AdamLibreWriter"
[ -f "$bin" ] || bin="$here/../target/release/AdamLibreWriter"
bin="${1:-$bin}"
install -Dm755 "$bin" "$HOME/.local/bin/AdamLibreWriter"
install -Dm644 "$here/../assets/icono.png" "$data/icons/hicolor/256x256/apps/adam-libre-writer.png"
mkdir -p "$data/applications"
sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/AdamLibreWriter\" %F|" \
    "$here/adam-libre-writer.desktop" > "$data/applications/adam-libre-writer.desktop"
update-desktop-database "$data/applications" 2>/dev/null || true
echo "Instalado. Buscá AdamLibreWriter en el menú de aplicaciones."
