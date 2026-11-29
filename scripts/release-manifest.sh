#!/usr/bin/env bash
# Write latest.json, the update manifest rlab checks (Tauri's static updater format):
#   scripts/release-manifest.sh <version> <dist folder> <notes file> <download base URL>
# Each platform key names one release file and the contents of its .sig (from
# `tauri signer sign`). The keys match InstallKind::manifest_key in
# crates/rlab-desktop/src/commands/updates/plan.rs. Fails when a file or signature is
# missing, so a release never offers an update it cannot deliver.
set -euo pipefail

version="${1:?usage: release-manifest.sh <version> <dist> <notes> <base-url>}"
dist="${2:?}"
notes_file="${3:?}"
base_url="${4:?}"
deb_version="${version//-/\~}"
pkg_version="${version//-/_}"

# key|file pattern (a glob inside dist)
entries=(
    "darwin-aarch64-app|rlab-$version-macos-aarch64.app.tar.gz"
    "windows-x86_64-nsis|rlab-$version-windows-x86_64-setup.exe"
    "linux-x86_64-appimage|rlab-$version-linux-x86_64.AppImage"
    "linux-x86_64-tarball|rlab-$version-linux-x86_64.tar.gz"
    "linux-x86_64-deb|rlab_${deb_version}_amd64.deb"
    "linux-x86_64-rpm|rlab-${deb_version}-*.x86_64.rpm"
    "linux-x86_64-arch|rlab-$pkg_version-*-x86_64.pkg.tar.zst"
)

platforms='{}'
for entry in "${entries[@]}"; do
    key="${entry%%|*}"
    pattern="${entry#*|}"
    shopt -s nullglob
    matches=("$dist"/$pattern)
    shopt -u nullglob
    if [[ ${#matches[@]} -ne 1 ]]; then
        echo "Expected one $pattern in $dist for $key, found ${#matches[@]}." >&2
        exit 1
    fi
    file="${matches[0]}"
    if [[ ! -s "$file.sig" ]]; then
        echo "$file has no signature ($file.sig)." >&2
        exit 1
    fi
    name="$(basename "$file")"
    platforms="$(jq --arg key "$key" --arg url "$base_url/$name" --rawfile sig "$file.sig" \
        '. + {($key): {url: $url, signature: ($sig | rtrimstr("\n"))}}' <<<"$platforms")"
done

jq -n \
    --arg version "$version" \
    --rawfile notes "$notes_file" \
    --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    --argjson platforms "$platforms" \
    '{version: $version, notes: ($notes | rtrimstr("\n")), pub_date: $date, platforms: $platforms}'
