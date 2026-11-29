#!/usr/bin/env bash
# Build the Linux AppImage and its updater signature:  scripts/package-appimage.sh [version]
# Writes dist/rlab-<version>-linux-x86_64.AppImage and .AppImage.sig. Needs the Linux
# build dependencies (README) plus `file`, and the signing key (scripts/bundle-desktop.sh).
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/rlab-desktop/Cargo.toml" | head -1)}"
bundle="${CARGO_TARGET_DIR:-$repo/target}/release/bundle/appimage"

rm -f "$bundle"/*.AppImage "$bundle"/*.AppImage.sig
# Runs the bundler's own AppImage tools without FUSE (CI runners have none).
APPIMAGE_EXTRACT_AND_RUN=1 "$repo/scripts/bundle-desktop.sh" appimage

shopt -s nullglob
built=("$bundle"/rlab_*.AppImage)
if [[ ${#built[@]} -ne 1 ]]; then
    echo "Expected one AppImage in $bundle, found ${#built[@]}." >&2
    exit 1
fi
mkdir -p "$repo/dist"
out="$repo/dist/rlab-$version-linux-x86_64.AppImage"
cp "${built[0]}" "$out"
cp "${built[0]}.sig" "$out.sig"
echo "$out"
