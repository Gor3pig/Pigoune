#!/usr/bin/env bash
set -euo pipefail

usage='usage: website/signed-bundle.sh REPO OUTPUT_BUNDLE SIGNING_KEY_ID'
repo=${1:?$usage}
bundle=${2:?$usage}
signing_key=${3:?$usage}
app=io.github.gor3pig.Pigoune
public_key=${PIGOUNE_PUBLIC_KEY:-$(dirname "$0")/pigoune.gpg}

flatpak build-sign --gpg-sign="$signing_key" ${GNUPGHOME:+--gpg-homedir="$GNUPGHOME"} "$repo" "$app"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    --repo-url=https://gor3pig.github.io/Pigoune/repo/ --gpg-keys="$public_key" \
    "$repo" "$bundle" "$app"
