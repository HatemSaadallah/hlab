#!/usr/bin/env bash
# Lay out hlab's files under a system root, as the .deb, .rpm and Arch packages install
# them:  scripts/stage-linux-root.sh <dest>
# Binaries come from HLAB_BIN_DIR (default target/release).
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
dest="$1"
bin="${HLAB_BIN_DIR:-$repo/target/release}"

install -Dm755 "$bin/hlab" "$dest/usr/bin/hlab"
install -Dm755 "$bin/hlab-desktop" "$dest/usr/bin/hlab-desktop"
install -Dm644 "$repo/packaging/linux/hlab.desktop" "$dest/usr/share/applications/hlab.desktop"
install -Dm644 "$repo/assets/brand/hlab.svg" "$dest/usr/share/icons/hicolor/scalable/apps/hlab.svg"
for size in 16 22 32 48 64 128 256 512; do
    install -Dm644 "$repo/assets/brand/hlab-$size.png" "$dest/usr/share/icons/hicolor/${size}x${size}/apps/hlab.png"
done
install -Dm644 "$repo/LICENSE" "$dest/usr/share/licenses/hlab/LICENSE"
