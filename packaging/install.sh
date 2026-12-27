#!/bin/sh
# ScarLiX Studio user-local installer (no root, no network).
# Installs into ~/.local by default; override with PREFIX=/path.
set -eu

PREFIX="${PREFIX:-$HOME/.local}"
HERE="$(cd "$(dirname "$0")" && pwd)"

install -Dm755 "$HERE/scarlix-studio" "$PREFIX/bin/scarlix-studio"
install -Dm644 "$HERE/org.scarlix.studio.desktop" \
    "$PREFIX/share/applications/org.scarlix.studio.desktop"
for size in 32 128 256 512; do
    case "$size" in
        32) icon="icons/32x32.png" ;;
        128) icon="icons/128x128.png" ;;
        256) icon="icons/128x128@2x.png" ;;
        512) icon="icons/icon.png" ;;
    esac
    install -Dm644 "$HERE/$icon" \
        "$PREFIX/share/icons/hicolor/${size}x${size}/apps/org.scarlix.studio.png"
done

echo "ScarLiX Studio installed to $PREFIX/bin/scarlix-studio"
echo "Run it with: $PREFIX/bin/scarlix-studio"
echo "Runtime needs: GTK 3 + WebKitGTK 4.1 (see README in this tarball)."
