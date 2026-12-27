#!/bin/sh
# Build the ScarLiX Studio release artifacts for this machine:
#   dist-release/scarlix-studio-<version>-linux-x86_64.tar.gz
#   dist-release/ScarLiX_Studio-<version>-x86_64.AppImage (when the
#     Tauri bundler can fetch/run linuxdeploy; skipped with a clear
#     message otherwise, never faked)
#   dist-release/SHA256SUMS + release-manifest.json
#
# Usage: scripts/build-release.sh [--skip-build]
#   --skip-build  reuse target/release/scarlix-studio as-is
#
# No signing key is bundled: integrity is the SHA-256 manifest.
# A signed installer needs the publisher's own key (see
# docs/release/README.md).
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="$(python3 -c "import json;print(json.load(open('package.json'))['version'])")"
ARCH="$(uname -m)"
OUT="$ROOT/dist-release"
STAGE="$OUT/scarlix-studio-$VERSION-linux-$ARCH"
mkdir -p "$OUT"

python3 scripts/generate-icons.py

if [ "${1:-}" != "--skip-build" ]; then
    npm ci
    npm run tauri build -- --no-bundle
fi

BIN=""
for candidate in target/release/scarlix-studio src-tauri/target/release/scarlix-studio; do
    if [ -x "$candidate" ]; then BIN="$candidate"; break; fi
done
[ -n "$BIN" ] || { echo "release binary not found" >&2; exit 1; }

# --- tarball -------------------------------------------------------
rm -rf "$STAGE"
mkdir -p "$STAGE/icons"
install -m755 "$BIN" "$STAGE/scarlix-studio"
install -m755 packaging/install.sh "$STAGE/install.sh"
install -m644 packaging/org.scarlix.studio.desktop "$STAGE/"
install -m644 LICENSE README.md CHANGELOG.md "$STAGE/"
cp src-tauri/icons/32x32.png src-tauri/icons/128x128.png \
   src-tauri/icons/128x128@2x.png src-tauri/icons/icon.png "$STAGE/icons/"
tar -C "$OUT" -czf "$OUT/scarlix-studio-$VERSION-linux-$ARCH.tar.gz" \
    "scarlix-studio-$VERSION-linux-$ARCH"
rm -rf "$STAGE"

# --- AppImage via the Tauri bundler --------------------------------
APPIMAGE=""
# appimagetool rejects icons without world-read permission, and
# linuxdeploy AppImages need extract-and-run where FUSE is absent.
chmod 644 src-tauri/icons/*.png
if APPIMAGE_EXTRACT_AND_RUN=1 npm run tauri build -- --bundles appimage; then
    :
else
    # The bundler may still have produced a complete AppDir and the
    # downloaded tools; finish packaging with the appimage plugin.
    for dir in target/release/bundle/appimage src-tauri/target/release/bundle/appimage; do
        if [ -d "$dir" ] && ls "$dir"/tools/linuxdeploy-plugin-appimage.AppImage >/dev/null 2>&1; then
            appdir="$(find "$dir" -maxdepth 1 -name '*.AppDir' | head -n 1)"
            if [ -n "$appdir" ]; then
                chmod -R a+rX "$appdir"
                (cd "$dir" && ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 \
                    ./tools/linuxdeploy-plugin-appimage.AppImage \
                    --appdir="$(basename "$appdir")") || true
            fi
        fi
    done
fi
found="$(find target src-tauri/target -path '*bundle/appimage/*.AppImage' ! -path '*/tools/*' 2>/dev/null | head -n 1)"
if [ -n "$found" ]; then
    APPIMAGE="ScarLiX_Studio-$VERSION-$ARCH.AppImage"
    cp "$found" "$OUT/$APPIMAGE"
    chmod +x "$OUT/$APPIMAGE"
fi
if [ -z "$APPIMAGE" ]; then
    echo "WARNING: AppImage bundle was not produced on this machine" >&2
    echo "(linuxdeploy/appimagetool unavailable or failed); tarball only." >&2
fi

# --- checksums + manifest ------------------------------------------
cd "$OUT"
rm -f SHA256SUMS release-manifest.json
for f in scarlix-studio-"$VERSION"-linux-"$ARCH".tar.gz ${APPIMAGE:+"$APPIMAGE"}; do
    sha256sum "$f" >> SHA256SUMS
done
python3 - "$VERSION" "$ARCH" <<'PY'
import hashlib, json, pathlib, sys
version, arch = sys.argv[1], sys.argv[2]
out = pathlib.Path(".")
artifacts = []
for line in (out / "SHA256SUMS").read_text().splitlines():
    digest, name = line.split(None, 1)
    name = name.strip().lstrip("*")
    artifacts.append({
        "file": name,
        "sha256": digest,
        "size": (out / name).stat().st_size,
    })
manifest = {
    "name": "ScarLiX Studio",
    "version": version,
    "platform": f"linux-{arch}",
    "license": "MIT",
    "signed": False,
    "signatureNote": "SHA-256 checksum manifest only; no publisher "
                     "signing key is bundled. Verify with sha256sum -c SHA256SUMS.",
    "runtime": "GTK 3 + WebKitGTK 4.1",
    "artifacts": artifacts,
}
(out / "release-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
print(json.dumps(manifest, indent=2))
PY
echo "Release artifacts in $OUT"
ls -la "$OUT"
