#!/bin/zsh
# Compila, empaqueta e instala ~/Applications/iPodKit.app, el comando `ipodkit` y el agente.
set -e
cd "$(dirname "$0")"
export PATH="$(brew --prefix rustup)/bin:$PATH"
cargo build --release

APP="$HOME/Applications/iPodKit.app"
STAGE="$(mktemp -d)/iPodKit.app"
mkdir -p "$STAGE/Contents/MacOS" "$STAGE/Contents/Resources"
cp target/release/ipodkit "$STAGE/Contents/MacOS/ipodkit"

# Icono: assets/icon_1024.png (lo dibuja assets/make_icon.swift) → AppIcon.icns
[ -f assets/icon_1024.png ] || swift assets/make_icon.swift assets/icon_1024.png
ICONSET="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon_1024.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/icon_1024.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$STAGE/Contents/Resources/AppIcon.icns"
cat > "$STAGE/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>com.ipodkit.app</string>
  <key>CFBundleName</key><string>iPodKit</string>
  <key>CFBundleDisplayName</key><string>iPodKit</string>
  <key>CFBundleExecutable</key><string>ipodkit</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleShortVersionString</key><string>0.5.0</string>
  <key>CFBundleVersion</key><string>5</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>iPodKit crea y actualiza playlists en la app Música.</string>
  <key>NSRemovableVolumesUsageDescription</key><string>iPodKit lee el registro de escuchas del iPod para enviarlas a Last.fm.</string>
</dict>
</plist>
EOF
# Firma: con IPODKIT_SIGN="Apple Development: …" (o cualquier certificado de firma de código)
# macOS debería dejar a iPodKit enviar notificaciones con su icono (sin probar); con la firma «ad-hoc» por
# defecto las notificaciones salen sin icono (vía osascript).
codesign --force --sign "${IPODKIT_SIGN:--}" --identifier com.ipodkit.app "$STAGE"

# Sustituir (no sobrescribir en sitio: macOS mataría el binario por la firma en caché).
rm -rf "$APP"
mkdir -p "$HOME/Applications"
mv "$STAGE" "$APP"
# Registrar la app (notificaciones con su icono, «Abrir con»…).
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP" || true
mkdir -p "$HOME/.local/bin"
ln -sf "$APP/Contents/MacOS/ipodkit" "$HOME/.local/bin/ipodkit"
"$APP/Contents/MacOS/ipodkit" install
echo "Listo: $APP"
