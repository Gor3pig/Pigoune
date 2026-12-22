#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n "s/^  version: '\(.*\)',$/\1/p" meson.build)
work=$PWD/_deb
root=$work/root

rm -rf "$work"
meson setup "$work/build" --prefix=/usr --buildtype=release
meson compile -C "$work/build"
DESTDIR=$root meson install -C "$work/build" --no-rebuild
strip --strip-unneeded "$root/usr/bin/pigoune"
docs=$root/usr/share/doc/pigoune
mkdir -p "$docs"
cat > "$docs/copyright" <<COPYRIGHT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Pigoune
Source: https://github.com/Gor3pig/Pigoune

Files: *
Copyright: 2026 Gor3pig and the Pigoune contributors
License: GPL-3+

Files: usr/share/fonts/comic-neue/*
Copyright: The Comic Neue Project Authors
License: OFL-1.1
 The license text is in /usr/share/fonts/comic-neue/LICENSE-comic-neue.

License: GPL-3+
 On Debian systems, the complete text of the GNU General Public License
 version 3 can be found in /usr/share/common-licenses/GPL-3.
COPYRIGHT
cat > "$docs/changelog" <<CHANGELOG
pigoune ($version) unstable; urgency=medium

  * Release $version, see the release notes on GitHub.

 -- Gor3pig <42821532+Gor3pig@users.noreply.github.com>  $(date -R -u)
CHANGELOG
gzip -9n "$docs/changelog"

mkdir -p "$work/shlibs/debian" "$root/DEBIAN"
printf 'Source: pigoune\n\nPackage: pigoune\nArchitecture: any\n' > "$work/shlibs/debian/control"
linked=$(cd "$work/shlibs" && dpkg-shlibdeps -O -e"$root/usr/bin/pigoune" 2>/dev/null | sed 's/^shlibs:Depends=//')

installed_size=$(du -sk --exclude=DEBIAN "$root" | cut -f1)
cat > "$root/DEBIAN/control" <<CONTROL
Package: pigoune
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: Gor3pig <42821532+Gor3pig@users.noreply.github.com>
Installed-Size: $installed_size
Depends: $linked, libgtk-4-1 (>= 4.22), libadwaita-1-0 (>= 1.9), glycin-loaders, bubblewrap, adwaita-icon-theme
Recommends: ghostscript, tesseract-ocr, tesseract-ocr-deu, tesseract-ocr-eng, tesseract-ocr-fra, tesseract-ocr-ita, tesseract-ocr-nld, tesseract-ocr-pol, tesseract-ocr-por, tesseract-ocr-spa
Section: graphics
Priority: optional
Homepage: https://gor3pig.github.io/Pigoune/
Description: Organize, find and reuse your graphic assets
 Pigoune is a GNOME application that keeps your icons, logos and
 illustrations in a local library: import them, find them again, tag and
 group them, convert them, annotate screenshots and reuse them anywhere.
 Everything stays on your computer.
CONTROL

(cd "$root" && find . -type f -not -path './DEBIAN/*' -printf '%P\n' | sort | xargs md5sum > DEBIAN/md5sums)
dpkg-deb --root-owner-group --build "$root" "$PWD/pigoune_${version}_$(dpkg --print-architecture).deb"
