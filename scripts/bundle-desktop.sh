#!/usr/bin/env bash
# Build hlab with Tauri's bundler, for the formats its updater installs:
#   scripts/bundle-desktop.sh app,dmg      (macOS)
#   scripts/bundle-desktop.sh appimage     (Linux)
# The hlab CLI is bundled next to hlab-desktop (Tauri's externalBin), and each bundle gets
# an updater signature (.sig). Signing needs TAURI_SIGNING_PRIVATE_KEY and
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD; the release workflow sets them from its secrets.
# Bundles land in target/release/bundle/<format>/.
set -euo pipefail

bundles="${1:?usage: bundle-desktop.sh <bundles, comma separated>}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
target_dir="${CARGO_TARGET_DIR:-$repo/target}"

cd "$repo"
if [[ ! -d crates/hlab-desktop/ui/node_modules ]]; then
    npm --prefix crates/hlab-desktop/ui ci
fi
CARGO_INCREMENTAL=0 cargo build --release --locked -p hlab-cli

# Tauri looks for binaries/hlab-<target triple> beside tauri.conf.json.
triple="$(rustc -vV | sed -n 's/^host: //p')"
mkdir -p crates/hlab-desktop/binaries
cp "$target_dir/release/hlab" "crates/hlab-desktop/binaries/hlab-$triple"
chmod 755 "crates/hlab-desktop/binaries/hlab-$triple"

cd crates/hlab-desktop
CARGO_INCREMENTAL=0 ./ui/node_modules/.bin/tauri build --ci \
    --bundles "$bundles" \
    --config tauri.release.conf.json \
    --features custom-protocol \
    -- --locked
