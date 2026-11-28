#!/usr/bin/env bash
# Build an RPM for Fedora and other RPM-based distributions:
#   scripts/package-rpm.sh [version]
# Needs rpmbuild (Fedora: dnf install rpm-build; Debian/Ubuntu: apt install rpm).
# With RLAB_PREBUILT=1 it packages target/release as it is instead of building.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/crates/rlab-desktop/Cargo.toml" | head -1)}"
# RPM versions cannot contain "-"; "~" sorts a pre-release before the release.
rpm_version="${version//-/\~}"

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
stage="$work/stage"
"$repo/scripts/stage-linux-root.sh" "$stage"

rpmbuild -bb \
    --define "_topdir $work/rpmbuild" \
    --define "rlab_version $rpm_version" \
    --define "rlab_stage $stage" \
    packaging/linux/rlab.spec
mkdir -p dist
cp "$work"/rpmbuild/RPMS/*/rlab-*.rpm dist/
ls dist/rlab-*.rpm
