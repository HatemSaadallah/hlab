#!/usr/bin/env bash
# Build a .deb for Debian and Ubuntu:  scripts/package-deb.sh [version]
# Needs dpkg-deb and dpkg-shlibdeps (apt install dpkg-dev). With HLAB_PREBUILT=1 it
# packages the existing release binaries (HLAB_BIN_DIR, default target/release).
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/hlab-desktop/Cargo.toml" | head -1)}"
# Debian versions sort "~" before the release, as RPM does.
deb_version="${version//-/\~}"

cd "$repo"
if [[ "${HLAB_PREBUILT:-}" != 1 ]]; then
    if [[ ! -d crates/hlab-desktop/ui/node_modules ]]; then
        npm --prefix crates/hlab-desktop/ui ci
    fi
    npm --prefix crates/hlab-desktop/ui run build
    CARGO_INCREMENTAL=0 cargo build --release --locked -p hlab-cli -p hlab-desktop --features hlab-desktop/custom-protocol
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$work/root"
"$repo/scripts/stage-linux-root.sh" "$root"
# Debian keeps licences under /usr/share/doc/<package>/copyright.
install -Dm644 LICENSE "$root/usr/share/doc/hlab/copyright"
rm -rf "$root/usr/share/licenses"

# The libraries the binaries link to, as Debian package names, worked out from the
# binaries themselves so the list never drifts from what is really needed.
mkdir -p "$work/debian"
printf 'Source: hlab\n\nPackage: hlab\nArchitecture: amd64\n' > "$work/debian/control"
depends="$(cd "$work" && dpkg-shlibdeps -O "root/usr/bin/hlab" "root/usr/bin/hlab-desktop" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')"
if [[ -z "$depends" ]]; then
    echo "dpkg-shlibdeps found no dependencies; is dpkg-dev installed?" >&2
    exit 1
fi

installed_kb="$(du -sk "$root" | cut -f1)"
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: hlab
Version: $deb_version
Architecture: amd64
Maintainer: Hatem Saadallah <26145787+HatemSaadallah@users.noreply.github.com>
Installed-Size: $installed_kb
Depends: $depends
Recommends: libayatana-appindicator3-1, git, openssh-client, rsync
Section: devel
Priority: optional
Homepage: https://github.com/HatemSaadallah/hlab
Description: Run coding agents on AI research: plan, run, check and present
 hlab is a desktop studio for running coding agents (Claude Code, Codex or AGY) on AI
 research. A prompt becomes a planned workflow of substeps; agents carry out each one,
 an independent checker reviews it, and every decision, run and file is traced.
CONTROL

mkdir -p dist
dpkg-deb --root-owner-group -Zxz --build "$root" "dist/hlab_${deb_version}_amd64.deb" > /dev/null
ls "dist/hlab_${deb_version}_amd64.deb"
