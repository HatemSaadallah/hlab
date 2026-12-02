#!/usr/bin/env bash
# Build hlab in release mode and install it for the current user, without sudo:
#   binaries      ~/.local/bin/hlab, ~/.local/bin/hlab-desktop
#   desktop entry ~/.local/share/applications/hlab.desktop
#   icons         ~/.local/share/icons/hicolor/<size>/apps/hlab.png (and scalable SVG)
# Run with --uninstall to remove exactly those files.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
icon_dir="$data_dir/icons/hicolor"
sizes=(16 22 32 48 64 128 256 512)

refresh_desktop() {
    if command -v update-desktop-database >/dev/null; then
        update-desktop-database "$data_dir/applications" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null; then
        gtk-update-icon-cache --quiet --ignore-theme-index "$icon_dir" || true
    fi
}

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$bin_dir/hlab" "$bin_dir/hlab-desktop" "$bin_dir/hlab-studio" "$data_dir/applications/hlab.desktop"
    rm -f "$icon_dir/scalable/apps/hlab.svg"
    for size in "${sizes[@]}"; do
        rm -f "$icon_dir/${size}x${size}/apps/hlab.png"
    done
    refresh_desktop
    echo "hlab uninstalled."
    exit 0
fi

cd "$repo"
if [[ ! -d crates/hlab-desktop/ui/node_modules ]]; then
    npm --prefix crates/hlab-desktop/ui ci
fi
npm --prefix crates/hlab-desktop/ui run build
CARGO_INCREMENTAL=0 cargo build --release --locked -p hlab-cli -p hlab-desktop --features hlab-desktop/custom-protocol

rm -f "$bin_dir/hlab-studio"
install -Dm755 target/release/hlab "$bin_dir/hlab"
install -Dm755 target/release/hlab-desktop "$bin_dir/hlab-desktop"
install -Dm644 packaging/linux/hlab.desktop "$data_dir/applications/hlab.desktop"
install -Dm644 assets/brand/hlab.svg "$icon_dir/scalable/apps/hlab.svg"
for size in "${sizes[@]}"; do
    install -Dm644 "assets/brand/hlab-$size.png" "$icon_dir/${size}x${size}/apps/hlab.png"
done
refresh_desktop

echo "Installed hlab into $bin_dir."
case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) echo "Add $bin_dir to PATH to run hlab and hlab-desktop from a terminal." ;;
esac
