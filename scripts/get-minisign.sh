#!/usr/bin/env bash
# Puts minisign for Linux in a folder, after checking that it is the one we know.
set -euo pipefail
cd "$1"
curl --proto '=https' -fsSL -o minisign.tar.gz \
    https://github.com/jedisct1/minisign/releases/download/2.0.1/minisign-2.0.1-linux.tar.gz
echo "a6e6f0eb5affcd13b730fcd04acc0537c9260ef03eee0b510af2c35255c4273d  minisign.tar.gz" | sha256sum -c --quiet -
tar -xzf minisign.tar.gz --warning=no-unknown-keyword minisign-linux/x86_64/minisign
mv minisign-linux/x86_64/minisign minisign
