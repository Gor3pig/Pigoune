#!/usr/bin/env bash
set -euo pipefail

dnf install -y --setopt=install_weak_deps=False \
    git gcc pkgconf-pkg-config gtk4-devel libadwaita-devel libseccomp-devel \
    lcms2-devel fontconfig-devel blueprint-compiler gettext glib2-devel \
    desktop-file-utils appstream glycin-loaders bubblewrap dejavu-sans-fonts ghostscript \
    tesseract tesseract-langpack-eng tesseract-langpack-fra

git config --system --add safe.directory '*'
git clone --quiet /src /work

useradd --create-home builder
export CARGO_HOME=/opt/cargo RUSTUP_HOME=/opt/rustup
mkdir -p "$CARGO_HOME" "$RUSTUP_HOME"
chown -R builder /work "$CARGO_HOME" "$RUSTUP_HOME"

su builder --command '
    set -euo pipefail
    curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain none
    source "$CARGO_HOME/env"
    cd /work
    PIGOUNE_REQUIRE_TEXT_READER=1 ./check.sh
'
