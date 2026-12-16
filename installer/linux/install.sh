#!/bin/sh
# Installeert SuosStorm voor de huidige gebruiker (geen root nodig).
# SuosStorm kan zichzelf daarna bijwerken vanuit Help → Controleren op updates.
set -e
cd "$(dirname "$0")"
BIN=suosstorm
[ "$(uname -m)" = "aarch64" ] && [ -f suosstorm-arm64 ] && BIN=suosstorm-arm64
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
install -m 0755 "$BIN" "$HOME/.local/bin/suosstorm"
install -m 0644 suosstorm.png "$HOME/.local/share/icons/hicolor/256x256/apps/suosstorm.png"
sed "s|^Exec=suosstorm|Exec=$HOME/.local/bin/suosstorm|" suosstorm.desktop > "$HOME/.local/share/applications/suosstorm.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "Geïnstalleerd. Start SuosStorm vanuit het programmamenu of met: suosstorm"
