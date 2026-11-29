#!/usr/bin/env bash
# Install an unpacked rlab release for the current user (no sudo), or remove it:
#   ./install.sh            ./install.sh --uninstall
# rlab runs this itself when it updates an install in ~/.local.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$bin_dir/rlab" "$bin_dir/rlab-desktop" "$bin_dir/rlab-studio" "$data_dir/applications/rlab.desktop"
    find "$data_dir/icons/hicolor" -path '*/apps/rlab.*' -delete 2>/dev/null || true
    echo "rlab uninstalled."
    exit 0
fi

# Write each binary beside the old one, then rename it over the old one: a running rlab
# keeps its file, and an interrupted install never leaves half a binary.
put_binary() {
    local source="$1" target="$2"
    local partial="$target.new.$$"
    install -Dm755 "$source" "$partial"
    mv -f "$partial" "$target"
}

rm -f "$bin_dir/rlab-studio"
put_binary "$here/bin/rlab" "$bin_dir/rlab"
put_binary "$here/bin/rlab-desktop" "$bin_dir/rlab-desktop"
install -Dm644 "$here/share/applications/rlab.desktop" "$data_dir/applications/rlab.desktop"
(cd "$here/share" && find icons -type f -exec install -Dm644 {} "$data_dir/{}" \;)
command -v update-desktop-database >/dev/null && update-desktop-database "$data_dir/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache --quiet --ignore-theme-index "$data_dir/icons/hicolor" || true
echo "Installed rlab into $bin_dir. It is also in your application menu."
