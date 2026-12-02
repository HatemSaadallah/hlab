#!/usr/bin/env bash
# Install an unpacked hlab release for the current user (no sudo), or remove it:
#   ./install.sh            ./install.sh --uninstall
# hlab runs this itself when it updates an install in ~/.local.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$bin_dir/hlab" "$bin_dir/hlab-desktop" "$bin_dir/hlab-studio" "$data_dir/applications/hlab.desktop"
    find "$data_dir/icons/hicolor" -path '*/apps/hlab.*' -delete 2>/dev/null || true
    echo "hlab uninstalled."
    exit 0
fi

# Write each binary beside the old one, then rename it over the old one: a running hlab
# keeps its file, and an interrupted install never leaves half a binary.
put_binary() {
    local source="$1" target="$2"
    local partial="$target.new.$$"
    install -Dm755 "$source" "$partial"
    mv -f "$partial" "$target"
}

rm -f "$bin_dir/hlab-studio"
put_binary "$here/bin/hlab" "$bin_dir/hlab"
put_binary "$here/bin/hlab-desktop" "$bin_dir/hlab-desktop"
install -Dm644 "$here/share/applications/hlab.desktop" "$data_dir/applications/hlab.desktop"
(cd "$here/share" && find icons -type f -exec install -Dm644 {} "$data_dir/{}" \;)
command -v update-desktop-database >/dev/null && update-desktop-database "$data_dir/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache --quiet --ignore-theme-index "$data_dir/icons/hicolor" || true
echo "Installed hlab into $bin_dir. It is also in your application menu."
