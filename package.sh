#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
[[ $(uname -sm) == "Linux x86_64" ]]
v=$(awk -F'"' '/^version =/{print $2;exit}' Cargo.toml)
name="Terminal-Zero-v$v-linux-x86_64"
cargo build --locked --release
mkdir -p dist
d=$(mktemp -d)
trap 'rm -rf -- "$d"' EXIT
mkdir "$d/$name"
cp README.md COPYING term.svg install.sh "${CARGO_TARGET_DIR:-target}/release/terminal-zero" "$d/$name/"
tar -C "$d" -czf "dist/$name.tar.gz" "$name"
mkdir "$d/home"
env -i PATH=/usr/bin:/bin HOME="$d/home" "$d/$name/install.sh"
cmp "$d/home/.local/bin/term" "$d/$name/terminal-zero"
cd dist
sha256sum "$name.tar.gz" >SHA256SUMS
sha256sum -c SHA256SUMS
