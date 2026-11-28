#!/usr/bin/env bash
# Build an Arch Linux package from the release tarball:
#   scripts/package-arch.sh dist/rlab-<version>-linux-x86_64.tar.gz [version]
# Run on Arch (needs base-devel) as a normal user: makepkg refuses to run as root.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
tarball="$(realpath "$1")"
version="${2:-$(basename "$tarball" | sed -n 's/^rlab-\(.*\)-linux-x86_64\.tar\.gz$/\1/p')}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$repo/packaging/arch/PKGBUILD" "$work/"
cp "$tarball" "$work/"
(
    cd "$work"
    RLAB_PKGVER="${version//-/_}" RLAB_TARBALL="$(basename "$tarball")" \
        PKGDEST="$work/out" makepkg --nodeps --noconfirm --force > /dev/null
)
mkdir -p "$repo/dist"
cp "$work"/out/rlab-*.pkg.tar.zst "$repo/dist/"
ls "$repo"/dist/rlab-*.pkg.tar.zst
