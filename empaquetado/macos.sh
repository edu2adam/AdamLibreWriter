#!/bin/sh
# Arma dist/AdamLibreWriter.app con el ejecutable ya compilado. Solo en una Mac.
# Uso: empaquetado/macos.sh [ruta-del-ejecutable]
set -eu
cd "$(dirname "$0")/.."
bin="${1:-target/release/AdamLibreWriter}"
app="dist/AdamLibreWriter.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/AdamLibreWriter"
sed "s/VERSION/$version/" empaquetado/Info.plist > "$app/Contents/Info.plist"
cp assets/icono.icns "$app/Contents/Resources/icono.icns"
# Firma local: sin ninguna firma, los Mac con Apple Silicon no lo ejecutan.
codesign --force --sign - "$app"
echo "Listo: $app"
