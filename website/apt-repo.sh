#!/usr/bin/env bash
set -euo pipefail

package=${1:?usage: website/apt-repo.sh DEB OUTPUT_REPO SIGNING_KEY_ID}
repo=${2:?usage: website/apt-repo.sh DEB OUTPUT_REPO SIGNING_KEY_ID}
signing_key=${3:?usage: website/apt-repo.sh DEB OUTPUT_REPO SIGNING_KEY_ID}
signing=(--batch --pinentry-mode loopback --passphrase '' --local-user "$signing_key")
suite=stable
binary=dists/$suite/main/binary-amd64

rm -rf "$repo"
mkdir -p "$repo/pool/main/p/pigoune" "$repo/$binary"
cp "$package" "$repo/pool/main/p/pigoune/"
cd "$repo"

apt-ftparchive packages pool > "$binary/Packages"
gzip -9nk "$binary/Packages"
apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=Pigoune \
    -o APT::FTPArchive::Release::Label=Pigoune \
    -o APT::FTPArchive::Release::Suite=$suite \
    -o APT::FTPArchive::Release::Codename=$suite \
    -o APT::FTPArchive::Release::Architectures=amd64 \
    -o APT::FTPArchive::Release::Components=main \
    release "dists/$suite" > "dists/$suite/Release"
gpg "${signing[@]}" --armor --detach-sign --output "dists/$suite/Release.gpg" "dists/$suite/Release"
gpg "${signing[@]}" --clearsign --output "dists/$suite/InRelease" "dists/$suite/Release"
