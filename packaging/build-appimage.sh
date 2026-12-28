#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n "s/^  version: '\(.*\)',$/\1/p" meson.build)
work=$PWD/_appimage
app=$work/AppDir
arch=x86_64
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
loaders=/usr/libexec/glycin-loaders
loader_conf=/usr/share/glycin-loaders
text_languages=(deu eng fra ita nld pol por spa)
bundled_packages=(ghostscript fonts-urw-base35 tesseract-ocr libleptonica6 libde265-0)
homepage=https://github.com/Gor3pig/Pigoune
heif_plugins=/usr/lib/$arch-linux-gnu/libheif/plugins
heif_plugin_names=(libheif-aomdec.so libheif-aomenc.so libheif-libde265.so)
update_information="gh-releases-zsync|Gor3pig|Pigoune|latest|Pigoune-*-$arch.AppImage.zsync"
excluded='^(libGL|libEGL|libGLX|libGLdispatch|libOpenGL|libgbm|libdrm|libnvidia|libcuda)'

rm -rf "$work"
mkdir -p "$app"
meson setup "$work/build" --prefix=/usr --buildtype=release
meson compile -C "$work/build"
DESTDIR=$app meson install -C "$work/build" --no-rebuild
mv "$app/usr/bin/pigoune" "$app/usr/bin/pigoune.real"

loader_dir=$(find "$loaders" -mindepth 1 -maxdepth 1 -type d | head -n 1)
loader_version=$(basename "$loader_dir")
mkdir -p "$app/usr/libexec/glycin-loaders/$loader_version" "$app/usr/share/glycin-loaders/$loader_version"
cp "$loader_dir"/* "$app/usr/libexec/glycin-loaders/$loader_version/"
cp -r "$loader_conf/$loader_version/conf.d" "$app/usr/share/glycin-loaders/$loader_version/"

gs_path=$(command -v gs)
cp "$gs_path" "$app/usr/bin/gs.real"
cp -a /usr/share/ghostscript "$app/usr/share/"
find /usr/share/ghostscript -type l | while read -r link; do
    rm "$app$link"
    if [ -e "$link" ]; then
        cp -rL "$link" "$app$link"
    fi
done
mkdir -p "$app/usr/share/fonts"
cp -rL /usr/share/fonts/type1/urw-base35 "$app/usr/share/fonts/urw-base35"

cp "$(command -v tesseract)" "$app/usr/bin/tesseract.real"
mkdir -p "$app/usr/share/tessdata/configs"
cp -L "$(find /usr/share/tesseract-ocr -path '*/configs/tsv' | head -n 1)" "$app/usr/share/tessdata/configs/"

licenses=$app/usr/share/licenses
for package in "${bundled_packages[@]}"; do
    mkdir -p "$licenses/$package"
    cp -L "/usr/share/doc/$package/copyright" "$licenses/$package/"
done

models=$licenses/tessdata-best
mkdir -p "$models"
python3 - build-aux/io.github.gor3pig.Pigoune.json <<'SOURCES' | while read -r sha256 url; do
import json, sys
modules = json.load(open(sys.argv[1]))["modules"]
for module in modules:
    if module["name"] == "tessdata-best":
        for source in module["sources"]:
            print(source["sha256"], source["url"])
SOURCES
    curl --proto '=https' --tlsv1.2 -sSfL "$url" -o "$models/$(basename "$url")"
    echo "$sha256  $models/$(basename "$url")" | sha256sum --check --quiet
done
for language in "${text_languages[@]}"; do
    mv "$models/$language.traineddata" "$app/usr/share/tessdata/"
done

wrapped=("$app/usr/bin/pigoune.real" "$app/usr/bin/gs.real" "$app/usr/bin/tesseract.real")
for loader in "$app/usr/libexec/glycin-loaders/$loader_version"/*; do
    wrapped+=("$loader")
done

mkdir -p "$app/usr/lib/libheif/plugins"
plugins=()
for name in "${heif_plugin_names[@]}"; do
    cp -L "$heif_plugins/$name" "$app/usr/lib/libheif/plugins/"
    plugins+=("$app/usr/lib/libheif/plugins/$name")
done
for binary in "${wrapped[@]}" "${plugins[@]}"; do
    if ldd "$binary" | grep 'not found'; then
        echo "$(basename "$binary") needs libraries that are not installed" >&2
        exit 1
    fi
    ldd "$binary" | sed -n 's/^[^=]*=> \(\/[^ ]*\) .*/\1/p;s/^[[:space:]]*\(\/[^ ]*\) (.*/\1/p' | while read -r library; do
        name=$(basename "$library")
        if ! [[ $name =~ $excluded ]]; then
            cp -L "$library" "$app/usr/lib/$name"
        fi
    done
done
glibc=$app/usr/lib/glibc
mkdir -p "$glibc/gconv"
dpkg -L libc6 | sed -n "s#^/usr/lib/$arch-linux-gnu/\([^/]*\.so\.[0-9]*\)\$#\1#p" | while read -r name; do
    rm -f "$app/usr/lib/$name"
    cp -L "/usr/lib/$arch-linux-gnu/$name" "$glibc/"
done
cp -r /usr/lib/"$arch"-linux-gnu/gconv/. "$glibc/gconv/"
test -x "$glibc/ld-linux-x86-64.so.2"
test -s "$glibc/libc.so.6"
glibc_minor=$(ldd --version | sed -n '1s/.* 2\.\([0-9]*\)$/\1/p')
test "$glibc_minor" -ge 43
cat > "$app/usr/lib/launch" <<LAUNCH
#!/bin/sh
root=\$1
shift
system=/lib64/ld-linux-x86-64.so.2
minor=\$("\$system" --version 2>/dev/null | sed -n '1s/.*release version 2\.\([0-9]*\).*/\1/p')
if [ "\${minor:-0}" -gt $glibc_minor ]; then
    exec "\$system" --library-path "\$root/usr/lib" "\$@"
fi
export GCONV_PATH="\$root/usr/lib/glibc/gconv"
exec "\$root/usr/lib/glibc/ld-linux-x86-64.so.2" --library-path "\$root/usr/lib:\$root/usr/lib/glibc" "\$@"
LAUNCH
chmod +x "$app/usr/lib/launch"

for binary in "${wrapped[@]}"; do
    real=$(basename "$binary")
    wrapper=${binary%.real}
    if [ "$binary" = "$wrapper" ]; then
        mv "$binary" "$binary.real"
        real=$real.real
    fi
    extra=
    if [ "$wrapper" = "$app/usr/bin/gs" ]; then
        extra='gs_root=$(ls -d "$root"/usr/share/ghostscript/*/ | head -n 1)
export GS_LIB="${gs_root}Resource/Init:${gs_root}Resource/Font:${gs_root}lib:${gs_root}iccprofiles"
export GS_FONTPATH="$root/usr/share/fonts/urw-base35"'
    elif [ "$wrapper" = "$app/usr/bin/tesseract" ]; then
        extra='export TESSDATA_PREFIX="$root/usr/share/tessdata"'
    elif [ "$(basename "$wrapper")" = glycin-heif ]; then
        extra='export LIBHEIF_PLUGIN_PATH="$root/usr/lib/libheif/plugins"'
    fi
    cat > "$wrapper" <<WRAPPER
#!/bin/sh
here=\$(dirname "\$(readlink -f "\$0")")
root=\${here%/usr/*}
$extra
exec "\$root/usr/lib/launch" "\$root" "\$here/$real" "\$@"
WRAPPER
    chmod +x "$wrapper"
done

readable=$("$app/usr/bin/tesseract" --list-langs)
for language in "${text_languages[@]}"; do
    grep -qx "$language" <<< "$readable"
done

schemas=$app/usr/share/glib-2.0/schemas
mkdir -p "$schemas"
cp /usr/share/glib-2.0/schemas/org.gtk.gtk4.Settings.*.xml "$schemas/"
glib-compile-schemas "$schemas"

mkdir -p "$app/usr/share/icons" "$app/usr/share/mime"
cp -r /usr/share/icons/Adwaita "$app/usr/share/icons/"
cp -r /usr/share/mime/. "$app/usr/share/mime/"
for domain in gtk40 libadwaita glib20; do
    for catalog in /usr/share/locale{,-langpack}/*/LC_MESSAGES/$domain.mo; do
        [ -e "$catalog" ] || continue
        target=$app/usr/share/locale/$(basename "$(dirname "$(dirname "$catalog")")")/LC_MESSAGES
        mkdir -p "$target"
        cp "$catalog" "$target/"
    done
done

for language in de es fr it nl pl pt_BR; do
    for domain in gtk40 libadwaita glib20; do
        test -s "$app/usr/share/locale/$language/LC_MESSAGES/$domain.mo"
    done
done

cat > "$app/AppRun" <<'APPRUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
export PIGOUNE_APPDIR=$here
export PATH="$here/usr/bin:$PATH"
export GSETTINGS_SCHEMA_DIR="$here/usr/share/glib-2.0/schemas"
export GLYCIN_DISABLE_SANDBOX=i-know-the-risks
export GSK_RENDERER=${GSK_RENDERER:-ngl}
runtimes=${XDG_RUNTIME_DIR:-/tmp}/pigoune-appimage-$(id -u)
for left in "$runtimes"/*; do
    [ -d "/proc/${left##*/}" ] || rm -rf "$left"
done
runtime=$runtimes/$$
rm -rf "$runtime"
for conf in "$here"/usr/share/glycin-loaders/*/conf.d; do
    version=$(basename "$(dirname "$conf")")
    mkdir -p "$runtime/share/glycin-loaders/$version/conf.d"
    for file in "$conf"/*.conf; do
        sed "s#/usr/libexec#$here/usr/libexec#" "$file" > "$runtime/share/glycin-loaders/$version/conf.d/$(basename "$file")"
    done
done
export XDG_DATA_DIRS="$runtime/share:$here/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "$here/usr/bin/pigoune" "$@"
APPRUN
chmod +x "$app/AppRun"

sed -e '/^DBusActivatable=/d' -e "/^\[Desktop Entry\]/a X-AppImage-Name=Pigoune\nX-AppImage-Version=$version\nX-AppImage-Arch=$arch\nX-AppImage-Homepage=$homepage\nX-AppImage-UpdateURL=$homepage" \
    "$app/usr/share/applications/io.github.gor3pig.Pigoune.desktop" > "$app/io.github.gor3pig.Pigoune.desktop"
cp "$app/usr/share/icons/hicolor/256x256/apps/io.github.gor3pig.Pigoune.png" "$app/"
ln -s io.github.gor3pig.Pigoune.png "$app/.DirIcon"

curl --proto '=https' --tlsv1.2 -sSfL "$runtime_url" -o "$work/runtime"
echo "$runtime_sha256  $work/runtime" | sha256sum --check --quiet
chmod +x "$work/runtime"
section=$(readelf -SW "$work/runtime" | sed -n 's/.*\.upd_info *PROGBITS *[0-9a-f]* *\([0-9a-f]*\) *\([0-9a-f]*\).*/\1 \2/p')
read -r section_offset section_size <<< "$section"
printf '%s' "$update_information" | dd of="$work/runtime" bs=1 seek=$((16#$section_offset)) conv=notrunc status=none
mksquashfs "$app" "$work/pigoune.squashfs" -root-owned -noappend -comp zstd -quiet
output=$PWD/Pigoune-$version-$arch.AppImage
cat "$work/runtime" "$work/pigoune.squashfs" > "$output"
chmod +x "$output"
zsyncmake -u "$(basename "$output")" -o "$output.zsync" "$output"
