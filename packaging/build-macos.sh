#!/usr/bin/env bash
# Crea Amministrabile.app (binario universale Apple Silicon + Intel) e il disco Amministrabile-macOS.dmg.
# Da eseguire su macOS. Variabile opzionale: CASACOMUNE_VERSIONE (es. 1.0.20).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSIONE="${CASACOMUNE_VERSIONE:-$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)}"
export MACOSX_DEPLOYMENT_TARGET=11.0

rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin

APP="dist/Amministrabile.app"
rm -rf dist/mac && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/amministrabile" \
  target/aarch64-apple-darwin/release/amministrabile target/x86_64-apple-darwin/release/amministrabile
cp packaging/condominio.icns "$APP/Contents/Resources/condominio.icns"
sed "s/@VERSIONE@/$VERSIONE/g" packaging/Info.plist > "$APP/Contents/Info.plist"
# firma "ad hoc": necessaria perché il programma parta su Apple Silicon (non è una firma di sviluppatore)
codesign --force --deep --sign - "$APP"

mkdir -p dist/mac && cp -R "$APP" dist/mac/
ln -s /Applications dist/mac/Applications
hdiutil create -volname "Amministrabile" -srcfolder dist/mac -ov -format UDZO dist/Amministrabile-macOS.dmg
echo "Creato dist/Amministrabile-macOS.dmg"
