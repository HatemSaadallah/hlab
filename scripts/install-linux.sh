#!/usr/bin/env bash
# Build rlab in release mode and install it for the current user, without sudo:
#   binaries      ~/.local/bin/rlab, ~/.local/bin/rlab-desktop
#   desktop entry ~/.local/share/applications/rlab.desktop
#   icons         ~/.local/share/icons/hicolor/<size>/apps/rlab.png (and scalable SVG)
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
    rm -f "$bin_dir/rlab" "$bin_dir/rlab-desktop" "$bin_dir/rlab-studio" "$data_dir/applications/rlab.desktop"
    rm -f "$icon_dir/scalable/apps/rlab.svg"
    for size in "${sizes[@]}"; do
        rm -f "$icon_dir/${size}x${size}/apps/rlab.png"
    done
    refresh_desktop
    echo "rlab uninstalled."
    exit 0
fi

cd "$repo"
if [[ ! -d crates/rlab-desktop/ui/node_modules ]]; then
    npm --prefix crates/rlab-desktop/ui ci
fi
npm --prefix crates/rlab-desktop/ui run build
CARGO_INCREMENTAL=0 cargo build --release --locked -p rlab-cli -p rlab-desktop --features rlab-desktop/custom-protocol

rm -f "$bin_dir/rlab-studio"
install -Dm755 target/release/rlab "$bin_dir/rlab"
install -Dm755 target/release/rlab-desktop "$bin_dir/rlab-desktop"
install -Dm644 packaging/linux/rlab.desktop "$data_dir/applications/rlab.desktop"
install -Dm644 assets/brand/rlab.svg "$icon_dir/scalable/apps/rlab.svg"
for size in "${sizes[@]}"; do
    install -Dm644 "assets/brand/rlab-$size.png" "$icon_dir/${size}x${size}/apps/rlab.png"
done
refresh_desktop

echo "Installed rlab into $bin_dir."
case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) echo "Add $bin_dir to PATH to run rlab and rlab-desktop from a terminal." ;;
esac
