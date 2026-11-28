#!/usr/bin/env bash
# Build a .deb for Debian and Ubuntu:  scripts/package-deb.sh [version]
# Needs dpkg-deb and dpkg-shlibdeps (apt install dpkg-dev). With RLAB_PREBUILT=1 it
# packages the existing release binaries (RLAB_BIN_DIR, default target/release).
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/rlab-desktop/Cargo.toml" | head -1)}"
# Debian versions sort "~" before the release, as RPM does.
deb_version="${version//-/\~}"

cd "$repo"
if [[ "${RLAB_PREBUILT:-}" != 1 ]]; then
    if [[ ! -d crates/rlab-desktop/ui/node_modules ]]; then
        npm --prefix crates/rlab-desktop/ui ci
    fi
    npm --prefix crates/rlab-desktop/ui run build
    CARGO_INCREMENTAL=0 cargo build --release --locked -p rlab-cli -p rlab-desktop --features rlab-desktop/custom-protocol
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$work/root"
"$repo/scripts/stage-linux-root.sh" "$root"
# Debian keeps licences under /usr/share/doc/<package>/copyright.
install -Dm644 LICENSE "$root/usr/share/doc/rlab/copyright"
rm -rf "$root/usr/share/licenses"

# The libraries the binaries link to, as Debian package names, worked out from the
# binaries themselves so the list never drifts from what is really needed.
mkdir -p "$work/debian"
printf 'Source: rlab\n\nPackage: rlab\nArchitecture: amd64\n' > "$work/debian/control"
depends="$(cd "$work" && dpkg-shlibdeps -O "root/usr/bin/rlab" "root/usr/bin/rlab-desktop" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')"
if [[ -z "$depends" ]]; then
    echo "dpkg-shlibdeps found no dependencies; is dpkg-dev installed?" >&2
    exit 1
fi

installed_kb="$(du -sk "$root" | cut -f1)"
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: rlab
Version: $deb_version
Architecture: amd64
Maintainer: Hatem Saadallah <26145787+HatemSaadallah@users.noreply.github.com>
Installed-Size: $installed_kb
Depends: $depends
Recommends: libayatana-appindicator3-1, git, openssh-client, rsync
Section: devel
Priority: optional
Homepage: https://github.com/HatemSaadallah/rlab
Description: Run coding agents on AI research: plan, run, check and present
 rlab is a desktop studio for running coding agents (Claude Code, Codex or AGY) on AI
 research. A prompt becomes a planned workflow of substeps; agents carry out each one,
 an independent checker reviews it, and every decision, run and file is traced.
CONTROL

mkdir -p dist
dpkg-deb --root-owner-group -Zxz --build "$root" "dist/rlab_${deb_version}_amd64.deb" > /dev/null
ls "dist/rlab_${deb_version}_amd64.deb"
