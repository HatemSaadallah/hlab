#!/usr/bin/env bash
# Build rlab with Tauri's bundler, for the formats its updater installs:
#   scripts/bundle-desktop.sh app,dmg      (macOS)
#   scripts/bundle-desktop.sh appimage     (Linux)
# The rlab CLI is bundled next to rlab-desktop (Tauri's externalBin), and each bundle gets
# an updater signature (.sig). Signing needs TAURI_SIGNING_PRIVATE_KEY and
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD; the release workflow sets them from its secrets.
# Bundles land in target/release/bundle/<format>/.
set -euo pipefail

bundles="${1:?usage: bundle-desktop.sh <bundles, comma separated>}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
target_dir="${CARGO_TARGET_DIR:-$repo/target}"

cd "$repo"
if [[ ! -d crates/rlab-desktop/ui/node_modules ]]; then
    npm --prefix crates/rlab-desktop/ui ci
fi
CARGO_INCREMENTAL=0 cargo build --release --locked -p rlab-cli

# Tauri looks for binaries/rlab-<target triple> beside tauri.conf.json.
triple="$(rustc -vV | sed -n 's/^host: //p')"
mkdir -p crates/rlab-desktop/binaries
cp "$target_dir/release/rlab" "crates/rlab-desktop/binaries/rlab-$triple"
chmod 755 "crates/rlab-desktop/binaries/rlab-$triple"

cd crates/rlab-desktop
CARGO_INCREMENTAL=0 ./ui/node_modules/.bin/tauri build --ci \
    --bundles "$bundles" \
    --config tauri.release.conf.json \
    --features custom-protocol \
    -- --locked
