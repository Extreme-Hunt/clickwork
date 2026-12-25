#!/usr/bin/env bash
# Signs the exe of a release: writes <file>.sig. Runs on Linux.
#
# Usage: sign.sh <file> <version> <system>
#
# Environment: UPDATER_SIGNING_KEY, the content of a minisign secret key file, and
# UPDATER_SIGNING_KEY_PASSWORD. PUBLIC_KEY is the file with the key that Clickwork trusts.
#
# In a release this has a job of its own, that runs nothing but this: whatever runs next to the key could take it.
set -euo pipefail
file=$1 version=$2 system=$3
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
public_key=${PUBLIC_KEY:-$here/../assets/updater.pub}
[[ -n "${UPDATER_SIGNING_KEY:-}" ]] || { echo "UPDATER_SIGNING_KEY is empty" >&2; exit 1; }

umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$here/get-minisign.sh" "$work"
printf '%s\n' "$UPDATER_SIGNING_KEY" >"$work/key"
"$work/minisign" -S -s "$work/key" -x "$work/sig" -m "$file" -c "signature from the Clickwork key" \
    -t "clickwork $version $system" <<<"${UPDATER_SIGNING_KEY_PASSWORD:-}" >"$work/log" 2>&1 \
    || { echo "signing failed: is the password right?" >&2; exit 1; }
# With any other key, no copy of Clickwork would take the update.
"$work/minisign" -V -q -p "$public_key" -x "$work/sig" -m "$file" \
    || { echo "the key doesn't belong to $public_key" >&2; exit 1; }
install -m 644 "$work/sig" "$file.sig"
echo "signed $file for $version $system"
