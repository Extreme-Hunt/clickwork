#!/usr/bin/env bash
# For the owner, once: makes the key with which releases are signed. Runs on Linux, or in WSL.
#
# Usage: make-key.sh <new file for the secret key, outside this folder>
#
# minisign asks for a password twice. The secret key and its password never belong in the repository. Without them,
# copies of Clickwork that people have can't be updated anymore, so keep a backup of both.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
key=$(realpath -m "${1:?give a file for the secret key}")
public_key=$here/../assets/updater.pub
[[ ! -e "$key" ]] || { echo "$key exists already" >&2; exit 1; }
[[ ! -s "$public_key" ]] || { echo "there is a key already: assets/updater.pub" >&2; exit 1; }
case "$key" in "$(dirname "$here")"/*) echo "choose a place outside the repository" >&2; exit 1 ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$here/get-minisign.sh" "$work"
mkdir -p "$(dirname "$key")"
"$work/minisign" -G -p "$work/key.pub" -s "$key"
cp "$work/key.pub" "$public_key"
echo "The secret key is $key"
echo "The public key is assets/updater.pub. Commit that one."
