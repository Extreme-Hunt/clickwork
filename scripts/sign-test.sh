#!/usr/bin/env bash
# Checks sign.sh with a new key: it signs, and refuses a wrong password, a wrong key and no key. With "keep"
# it also replaces the files in tests/signing, with which the tests check that Clickwork accepts the signature.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$here/get-minisign.sh" "$work"
make_key() { printf 'secret\nsecret\n' | "$work/minisign" -G -f -p "$work/$1.pub" -s "$work/$1.key" >/dev/null; }
make_key test
make_key other
printf 'This stands for clickwork.exe.\n' >"$work/file"

UPDATER_SIGNING_KEY=$(cat "$work/test.key")
export UPDATER_SIGNING_KEY UPDATER_SIGNING_KEY_PASSWORD=secret PUBLIC_KEY="$work/test.pub"
sign() { "$here/sign.sh" "$work/file" 9.8.7 windows-x86_64; }
sign
if [[ "${1:-}" == keep ]]; then
    cp "$work/file" "$work/file.sig" "$work/test.pub" "$here/../tests/signing/"
fi

refused() {
    rm -f "$work/file.sig"
    if sign >"$work/out" 2>&1 || [[ -e "$work/file.sig" ]] || ! grep -q "$2" "$work/out"; then
        cat "$work/out"
        echo "sign.sh accepts $1" >&2
        exit 1
    fi
    echo "refused: $1"
}
UPDATER_SIGNING_KEY_PASSWORD=wrong refused "a wrong password" "signing failed"
PUBLIC_KEY="$work/other.pub" refused "another key" "doesn't belong"
UPDATER_SIGNING_KEY="" refused "no key" "is empty"
