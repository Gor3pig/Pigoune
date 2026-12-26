#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
output=${1:?usage: website/film.sh SITE_DIR}
release=https://github.com/Gor3pig/Pigoune/releases/download/launch-film-1

mkdir -p "$output/film"
for language in en fr; do
    curl --fail --silent --show-error --location --retry 3 \
        "$release/pigoune-film-$language.mp4" --output "$output/film/pigoune-film-$language.mp4"
done
cd "$output/film"
sha256sum --check "$here/film.sha256"
