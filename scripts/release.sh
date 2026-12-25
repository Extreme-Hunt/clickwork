#!/usr/bin/env bash
# Builds dist/clickwork.exe, without the folder names of this PC in it. Run it in Git Bash.
set -euo pipefail
cd "$(dirname "$0")/.."
host=$(rustc -vV | sed -n 's/^host: //p')
[ "$host" = x86_64-pc-windows-gnu ] || { echo "expected the GNU toolchain, found $host" >&2; exit 1; }
home=$(cygpath -w "$HOME")
here=$(cygpath -w "$PWD")
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$home=~"$'\x1f'"--remap-path-prefix=$here=."
cargo build --release --locked --target-dir target/dist
mkdir -p dist
cp target/dist/release/clickwork.exe dist/
name=$(basename "$HOME")
if grep -aqi -e "Users.$name" -e "$name" dist/clickwork.exe; then
    echo "the exe contains the name of this account" >&2
    exit 1
fi
ls -l dist/clickwork.exe
