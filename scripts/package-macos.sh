#!/usr/bin/env bash
# Build hlab.app, the .dmg and the app's update archive on macOS:
#   scripts/package-macos.sh [version]
# Writes dist/hlab-<version>-macos-<arch>.dmg (to install from) and
# dist/hlab-<version>-macos-<arch>.app.tar.gz with its .sig (what the updater downloads).
# The app holds hlab-desktop and the hlab CLI side by side. It is not signed or notarized
# by Apple; see README for opening it the first time.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/hlab-desktop/Cargo.toml" | head -1)}"
arch="$(uname -m)"
# The update manifest uses Rust's name for Apple silicon.
[[ "$arch" == arm64 ]] && arch=aarch64
bundle="${CARGO_TARGET_DIR:-$repo/target}/release/bundle"

rm -rf "$bundle/macos" "$bundle/dmg"
"$repo/scripts/bundle-desktop.sh" app,dmg

shopt -s nullglob
dmgs=("$bundle"/dmg/hlab_*.dmg)
if [[ ${#dmgs[@]} -ne 1 || ! -f "$bundle/macos/hlab.app.tar.gz.sig" ]]; then
    echo "Expected one .dmg and a signed hlab.app.tar.gz in $bundle." >&2
    exit 1
fi
mkdir -p "$repo/dist"
out="$repo/dist/hlab-$version-macos-$arch"
cp "${dmgs[0]}" "$out.dmg"
cp "$bundle/macos/hlab.app.tar.gz" "$out.app.tar.gz"
cp "$bundle/macos/hlab.app.tar.gz.sig" "$out.app.tar.gz.sig"
ls "$out".*
