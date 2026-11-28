#!/usr/bin/env bash
# Lay out rlab's files under a system root, as the .deb, .rpm and Arch packages install
# them:  scripts/stage-linux-root.sh <dest>
# Binaries come from RLAB_BIN_DIR (default target/release).
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
dest="$1"
bin="${RLAB_BIN_DIR:-$repo/target/release}"

install -Dm755 "$bin/rlab" "$dest/usr/bin/rlab"
install -Dm755 "$bin/rlab-desktop" "$dest/usr/bin/rlab-desktop"
install -Dm644 "$repo/packaging/linux/rlab.desktop" "$dest/usr/share/applications/rlab.desktop"
install -Dm644 "$repo/assets/brand/rlab.svg" "$dest/usr/share/icons/hicolor/scalable/apps/rlab.svg"
for size in 16 22 32 48 64 128 256 512; do
    install -Dm644 "$repo/assets/brand/rlab-$size.png" "$dest/usr/share/icons/hicolor/${size}x${size}/apps/rlab.png"
done
install -Dm644 "$repo/LICENSE" "$dest/usr/share/licenses/rlab/LICENSE"
