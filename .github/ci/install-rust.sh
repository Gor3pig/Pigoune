#!/usr/bin/env bash
set -euo pipefail

version=1.29.4
sha256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl --proto '=https' --tlsv1.2 -sSfL -o "$work/rustup-init" \
    "https://static.rust-lang.org/rustup/archive/$version/x86_64-unknown-linux-gnu/rustup-init"
echo "$sha256  $work/rustup-init" | sha256sum --check --quiet
chmod +x "$work/rustup-init"
"$work/rustup-init" -y --profile minimal --default-toolchain none
