#!/usr/bin/env bash
# The version being released: the tag without its leading "v" when building a tag,
# otherwise the desktop crate's version.
set -euo pipefail
if [[ "${GITHUB_REF_TYPE:-}" == "tag" && "${GITHUB_REF_NAME:-}" == v* ]]; then
    echo "${GITHUB_REF_NAME#v}"
else
    sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../crates/rlab-desktop/Cargo.toml" | head -1
fi
