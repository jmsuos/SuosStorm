#!/bin/bash
# Bouwt SuosStorm voor Linux (amd64 en arm64) en maakt .deb-pakketten voor
# Ubuntu, Linux Mint en Debian. Draait op Ubuntu; voor arm64 is
# gcc-aarch64-linux-gnu nodig.
#   SUOS_VERSION=1.0.0 installer/linux/build-linux.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
export SUOS_VERSION=${SUOS_VERSION:-$(tr -d ' \n\r' < VERSION)}
OUT=dist/linux
rm -rf "$OUT" && mkdir -p "$OUT"

export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
cargo build --release --locked --target x86_64-unknown-linux-gnu
cargo build --release --locked --target aarch64-unknown-linux-gnu
install -m 0755 target/x86_64-unknown-linux-gnu/release/suosstorm "$OUT/suosstorm"
install -m 0755 target/aarch64-unknown-linux-gnu/release/suosstorm "$OUT/suosstorm-arm64"
cp installer/linux/suosstorm.desktop installer/linux/suosstorm.png installer/linux/install.sh LICENSE "$OUT/"
chmod 0755 "$OUT/install.sh"

for arch in amd64 arm64; do
  root=$(mktemp -d)
  mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" \
    "$root/usr/share/icons/hicolor/256x256/apps" "$root/usr/share/pixmaps" "$root/usr/share/doc/suosstorm"
  bin="$OUT/suosstorm"
  [ $arch = arm64 ] && bin="$OUT/suosstorm-arm64"
  install -m 0755 "$bin" "$root/usr/bin/suosstorm"
  install -m 0644 installer/linux/suosstorm.desktop "$root/usr/share/applications/"
  install -m 0644 installer/linux/suosstorm.png "$root/usr/share/icons/hicolor/256x256/apps/"
  install -m 0644 installer/linux/suosstorm.png "$root/usr/share/pixmaps/"
  install -m 0644 README.md "$root/usr/share/doc/suosstorm/"
  install -m 0644 LICENSE "$root/usr/share/doc/suosstorm/copyright"
  size=$(du -sk "$root/usr" | cut -f1)
  cat > "$root/DEBIAN/control" <<EOF
Package: suosstorm
Version: ${SUOS_VERSION}
Section: devel
Priority: optional
Architecture: $arch
Installed-Size: $size
Maintainer: SuosStorm <noreply@localhost>
Homepage: https://github.com/jmsuos/SuosStorm
Depends: libc6 (>= 2.31), libgl1, libxkbcommon0, curl
Recommends: git, xdg-desktop-portal, policykit-1 | polkitd
Description: Lichtgewicht, native code-IDE (geinspireerd op PhpStorm)
 Editor met syntaxkleuren, taalservers (LSP), Git, debugger voor PHP
 (Xdebug) en Node.js, terminal, HTTP-client en meer, in een enkel programma.
EOF
  chmod 0755 "$root" "$root/DEBIAN"
  dpkg-deb --root-owner-group --build "$root" "$OUT/suosstorm_${SUOS_VERSION}_${arch}.deb" >/dev/null
  rm -rf "$root"
done
ls -l "$OUT"
