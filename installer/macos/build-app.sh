#!/bin/bash
# Bouwt SuosStorm.app (universeel: Apple silicon + Intel), een .dmg om hem te
# installeren en een .zip voor updates vanuit de app. Draait op macOS (de macOS-
# runner van GitHub): nodig zijn Rust met beide targets en de Xcode-
# opdrachtregeltools (lipo, codesign, iconutil, sips, hdiutil, ditto).
#   SUOS_VERSION=1.0.0 SUOS_VERSION_NUM=1.0.0.0 installer/macos/build-app.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
export SUOS_VERSION=${SUOS_VERSION:-$(tr -d ' \n\r' < VERSION)}
VERSION_NUM=${SUOS_VERSION_NUM:-${SUOS_VERSION%%[-+]*}}
OUT=dist/macos
APP="$OUT/SuosStorm.app"
rm -rf "$OUT" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin
lipo -create -output "$APP/Contents/MacOS/SuosStorm" \
  target/aarch64-apple-darwin/release/suosstorm target/x86_64-apple-darwin/release/suosstorm
lipo -info "$APP/Contents/MacOS/SuosStorm"

sed -e "s/@VERSION@/$SUOS_VERSION/" -e "s/@VERSION_NUM@/$VERSION_NUM/" installer/macos/Info.plist > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
cp LICENSE "$APP/Contents/Resources/LICENSE.txt"

# icoon uit het logo
ICONSET="$OUT/SuosStorm.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/SuosStorm_icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/SuosStorm_icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/SuosStorm.icns"
rm -rf "$ICONSET"

# ad-hoc-handtekening (geen Apple Developer ID): nodig voor Apple silicon
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

# zip voor updates vanuit de app (ditto bewaart rechten en handtekening)
ditto -c -k --keepParent "$APP" "$OUT/SuosStorm-$SUOS_VERSION-macos.zip"

# schijfkopie: SuosStorm naar Programma's slepen
STAGE="$OUT/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "SuosStorm $SUOS_VERSION" -srcfolder "$STAGE" -ov -format UDZO "$OUT/SuosStorm-$SUOS_VERSION-macos.dmg" >/dev/null
rm -rf "$STAGE"
ls -l "$OUT"
