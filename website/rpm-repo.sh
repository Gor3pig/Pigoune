#!/usr/bin/env bash
set -euo pipefail

package=${1:?usage: website/rpm-repo.sh RPM OUTPUT_REPO SIGNING_KEY_ID}
repo=${2:?usage: website/rpm-repo.sh RPM OUTPUT_REPO SIGNING_KEY_ID}
signing_key=${3:?usage: website/rpm-repo.sh RPM OUTPUT_REPO SIGNING_KEY_ID}
base_url=https://gor3pig.github.io/Pigoune

rm -rf "$repo"
mkdir -p "$repo"
cp "$package" "$repo/"
rpmsign --define "_gpg_name $signing_key" ${GNUPGHOME:+--define "_gpg_path $GNUPGHOME"} --addsign "$repo"/*.rpm
createrepo_c --quiet "$repo"
gpg --batch --pinentry-mode loopback --passphrase '' --local-user "$signing_key" \
    --armor --detach-sign --output "$repo/repodata/repomd.xml.asc" "$repo/repodata/repomd.xml"
cat > "$repo/pigoune.repo" <<REPO
[pigoune]
name=Pigoune
baseurl=$base_url/rpm/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$base_url/pigoune-packages.asc
REPO
