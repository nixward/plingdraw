#!/bin/bash
# Writes the part of CHANGELOG.md about a version, for its page on GitHub.
#
#   packaging/release-notes.sh v0.1.0
#
# Fails if Cargo.toml has another version, or if the changelog has nothing under a heading such as
# "## 0.1.0" or "## 0.1.0 - 2027-01-31". For a pre-release such as v0.1.0-rc.1 it is "## Unreleased".
set -euo pipefail
tag=${1:?usage: release-notes.sh TAG}
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [[ $tag != "v$version" ]]; then
    echo "The tag is $tag, but the version in Cargo.toml is $version" >&2
    exit 1
fi

heading=$version
[[ $version == *-* ]] && heading=Unreleased

# GitHub shows each line break in these notes, so lines that were only wrapped are joined.
notes=$(awk -v heading="$heading" '
    $1 == "##" { found = $2 == heading; next }
    !found { next }
    /^  [^ -]/ { sub(/^ +/, ""); line = line " " $0; next }
    { print line; line = $0 }
    END { print line }
' CHANGELOG.md | sed '/./,$!d')
if [[ -z $notes ]]; then
    echo "CHANGELOG.md has nothing under \"## $heading\"" >&2
    exit 1
fi
printf '%s\n' "$notes"
