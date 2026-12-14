#!/bin/zsh
# Crea el instalador iPodKit-<versión>.dmg con fondo Retina, icono de volumen y ventana configurada.
# Uso: ./dmg.sh [--skip-bundle]
set -euo pipefail
cd "$(dirname "$0")"

SKIP_BUNDLE=0
for arg in "$@"; do
  case "$arg" in
    --skip-bundle) SKIP_BUNDLE=1 ;;
    *) echo "Uso: ./dmg.sh [--skip-bundle]" >&2; exit 1 ;;
  esac
done

[ "$SKIP_BUNDLE" -eq 1 ] || ./bundle.sh

VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
[ -n "$VER" ] || { echo "No se encontró version en Cargo.toml" >&2; exit 1; }

APP="$HOME/Applications/iPodKit.app"
[ -d "$APP" ] || { echo "No existe $APP (ejecuta sin --skip-bundle)" >&2; exit 1; }

OUT="iPodKit-${VER}.dmg"
VOL="iPodKit"
WORK="$(mktemp -d)"
DEV=""

cleanup() {
  if [ -n "$DEV" ]; then
    hdiutil detach "$DEV" -quiet 2>/dev/null || hdiutil detach "$DEV" -force -quiet 2>/dev/null || true
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT

# Desmontar si había un volumen previo con el mismo nombre.
if [ -d "/Volumes/$VOL" ]; then
  hdiutil detach "/Volumes/$VOL" -quiet || true
fi

# Fondo Retina (@1x + @2x combinados en TIFF multipágina).
swift assets/make_dmg_bg.swift "$VER" "$WORK/bg_1x.png" "$WORK/bg_2x.png" >/dev/null
tiffutil -cathidpicheck "$WORK/bg_1x.png" "$WORK/bg_2x.png" -out "$WORK/background.tiff"

# Carpeta temporal con los elementos del volumen.
STAGE="$WORK/stage"
mkdir -p "$STAGE/.background"
cp -R "$APP" "$STAGE/iPodKit.app"
SetFile -a E "$STAGE/iPodKit.app"
ln -s /Applications "$STAGE/Applications"
cp "$WORK/background.tiff" "$STAGE/.background/background.tiff"

# Imagen intermedia en lectura/escritura (HFS+ para conservar el .DS_Store y el icono del volumen).
hdiutil create -volname "$VOL" -srcfolder "$STAGE" -ov -format UDRW -fs HFS+ -size 32m "$WORK/rw.dmg" >/dev/null
DEV="$(hdiutil attach -readwrite -noverify -noautoopen "$WORK/rw.dmg" | awk '/\/Volumes\// {print $1; exit}')"
MOUNT="/Volumes/$VOL"
[ -n "$DEV" ] && [ -d "$MOUNT" ] || { echo "No se pudo montar la imagen temporal" >&2; exit 1; }

SetFile -a V "$MOUNT/.background"

# Configurar la ventana en Finder (tamaño, sin barras, fondo Retina y posición exacta).
osascript <<'EOF'
tell application "Finder"
  tell disk "iPodKit"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set bounds of container window to {200, 120, 860, 568}
    set viewOptions to icon view options of container window
    set arrangement of viewOptions to not arranged
    set icon size of viewOptions to 112
    set text size of viewOptions to 13
    set background picture of viewOptions to file ".background:background.tiff"
    set position of item "iPodKit.app" of container window to {180, 190}
    set position of item "Applications" of container window to {480, 190}
    close
    open
    update without registering applications
    delay 2
    close
  end tell
end tell
EOF

cp "$APP/Contents/Resources/AppIcon.icns" "$MOUNT/.VolumeIcon.icns"
SetFile -a C "$MOUNT"
SetFile -a V "$MOUNT/.VolumeIcon.icns"

rm -rf "$MOUNT/.fseventsd" "$MOUNT/.Trashes" 2>/dev/null || true
sync
hdiutil detach "$DEV" -quiet
DEV=""

rm -f "$OUT" "${OUT}.sha256"
hdiutil convert "$WORK/rw.dmg" -format UDZO -imagekey zlib-level=9 -o "$OUT" >/dev/null
shasum -a 256 "$OUT" > "${OUT}.sha256"
echo "Listo: $OUT ($(du -h "$OUT" | awk '{print $1}'))"
