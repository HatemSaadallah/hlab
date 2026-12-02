#!/usr/bin/env bash
# Build a Linux release tarball:  scripts/package-linux.sh [version]
# The tarball unpacks to hlab-<version>-linux-x86_64/ with the binaries, the desktop
# entry, the icons and install.sh, which installs them for the current user.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/hlab-desktop/Cargo.toml" | head -1)}"
name="hlab-$version-linux-$(uname -m)"
stage="$repo/dist/$name"

cd "$repo"
# With HLAB_PREBUILT=1, package the existing binaries in HLAB_BIN_DIR (default
# target/release) instead of building.
if [[ "${HLAB_PREBUILT:-}" != 1 ]]; then
    if [[ ! -d crates/hlab-desktop/ui/node_modules ]]; then
        npm --prefix crates/hlab-desktop/ui ci
    fi
    npm --prefix crates/hlab-desktop/ui run build
    CARGO_INCREMENTAL=0 cargo build --release --locked -p hlab-cli -p hlab-desktop --features hlab-desktop/custom-protocol
fi
bin="${HLAB_BIN_DIR:-$repo/target/release}"

rm -rf "$stage"
install -Dm755 "$bin/hlab" "$stage/bin/hlab"
install -Dm755 "$bin/hlab-desktop" "$stage/bin/hlab-desktop"
install -Dm644 packaging/linux/hlab.desktop "$stage/share/applications/hlab.desktop"
install -Dm644 assets/brand/hlab.svg "$stage/share/icons/hicolor/scalable/apps/hlab.svg"
for size in 16 22 32 48 64 128 256 512; do
    install -Dm644 "assets/brand/hlab-$size.png" "$stage/share/icons/hicolor/${size}x${size}/apps/hlab.png"
done
install -Dm755 packaging/linux/install.sh "$stage/install.sh"
install -Dm644 LICENSE "$stage/LICENSE"
tar -C "$repo/dist" -czf "$repo/dist/$name.tar.gz" "$name"
rm -rf "$stage"
echo "$repo/dist/$name.tar.gz"
