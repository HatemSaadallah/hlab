#!/usr/bin/env bash
# The version being released: the tag without its leading "v" when building a tag,
# otherwise the desktop crate's version.
#
# A tag must match the version built into the app (crates/hlab-desktop/Cargo.toml and
# tauri.conf.json): the updater compares the running version with the released one, so a
# mismatch would offer the same release as an update forever.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
crate="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/crates/hlab-desktop/Cargo.toml" | head -1)"
config="$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$here/crates/hlab-desktop/tauri.conf.json" | head -1)"

if [[ "$crate" != "$config" ]]; then
    echo "crates/hlab-desktop/Cargo.toml says $crate but tauri.conf.json says $config." >&2
    exit 1
fi
if [[ "${GITHUB_REF_TYPE:-}" == "tag" && "${GITHUB_REF_NAME:-}" == v* ]]; then
    tagged="${GITHUB_REF_NAME#v}"
    if [[ "$tagged" != "$crate" ]]; then
        echo "The tag says $tagged but the app is version $crate; bump the version first." >&2
        exit 1
    fi
    echo "$tagged"
else
    echo "$crate"
fi
