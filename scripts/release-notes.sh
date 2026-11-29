#!/usr/bin/env bash
# Print a version's release notes from CHANGELOG.md:  scripts/release-notes.sh <version>
# The notes are the lines under "## <version>" up to the next "## " heading. They become
# the GitHub release text and the notes rlab's update badge shows. Fails when the section
# is missing or empty, so no release ships without notes.
set -euo pipefail

version="${1:?usage: release-notes.sh <version>}"
changelog="${CHANGELOG:-$(cd "$(dirname "$0")/.." && pwd)/CHANGELOG.md}"

if [[ ! -f "$changelog" ]]; then
    echo "No $changelog; add a \"## $version\" section with the release notes." >&2
    exit 1
fi

notes="$(awk -v version="$version" '
    /^## / {
        heading = substr($0, 4)
        gsub(/[][]/, "", heading)
        sub(/^v/, "", heading)
        split(heading, words, /[ \t]/)
        inside = (words[1] == version)
        next
    }
    inside { print }
' "$changelog")"

# Without blank lines at either end.
trimmed="$(printf '%s\n' "$notes" | sed -e '/./,$!d' | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}')"
if [[ -z "${trimmed//[[:space:]]/}" ]]; then
    echo "CHANGELOG.md has no notes under \"## $version\"; write them before releasing." >&2
    exit 1
fi
printf '%s\n' "$trimmed"
