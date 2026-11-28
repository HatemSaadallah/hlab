#!/usr/bin/env bash
# Build a Linux release tarball:  scripts/package-linux.sh [version]
# The tarball unpacks to rlab-<version>-linux-x86_64/ with the binaries, the desktop
# entry, the icons and install.sh, which installs them for the current user.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/rlab-desktop/Cargo.toml" | head -1)}"
name="rlab-$version-linux-$(uname -m)"
stage="$repo/dist/$name"

cd "$repo"
# With RLAB_PREBUILT=1, package the existing binaries in RLAB_BIN_DIR (default
# target/release) instead of building.
if [[ "${RLAB_PREBUILT:-}" != 1 ]]; then
    if [[ ! -d crates/rlab-desktop/ui/node_modules ]]; then
        npm --prefix crates/rlab-desktop/ui ci
    fi
    npm --prefix crates/rlab-desktop/ui run build
    CARGO_INCREMENTAL=0 cargo build --release --locked -p rlab-cli -p rlab-desktop --features rlab-desktop/custom-protocol
fi
bin="${RLAB_BIN_DIR:-$repo/target/release}"

rm -rf "$stage"
install -Dm755 "$bin/rlab" "$stage/bin/rlab"
install -Dm755 "$bin/rlab-desktop" "$stage/bin/rlab-desktop"
install -Dm644 packaging/linux/rlab.desktop "$stage/share/applications/rlab.desktop"
install -Dm644 assets/brand/rlab.svg "$stage/share/icons/hicolor/scalable/apps/rlab.svg"
for size in 16 22 32 48 64 128 256 512; do
    install -Dm644 "assets/brand/rlab-$size.png" "$stage/share/icons/hicolor/${size}x${size}/apps/rlab.png"
done
install -Dm755 packaging/linux/install.sh "$stage/install.sh"
install -Dm644 LICENSE "$stage/LICENSE"
tar -C "$repo/dist" -czf "$repo/dist/$name.tar.gz" "$name"
rm -rf "$stage"
echo "$repo/dist/$name.tar.gz"
