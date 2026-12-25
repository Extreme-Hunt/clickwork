#!/usr/bin/env bash
# Prints what CHANGELOG.md says about a version. Fails if it says nothing.
set -euo pipefail
notes=$(awk -v version="$1" '/^## /{ found = $2 == version; next } found' "$(dirname "${BASH_SOURCE[0]}")/../CHANGELOG.md")
[[ -n "${notes//[[:space:]]/}" ]] || { echo "CHANGELOG.md has nothing about $1" >&2; exit 1; }
sed '/./,$!d' <<<"$notes"
