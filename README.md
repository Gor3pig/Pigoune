<div align="center">

<img src="data/icons/pigoune-256x256.png" alt="Pigoune" width="160" height="160">

# Pigoune

**P**latform for **I**cons and **G**raphics **O**rganized, **U**nified, **N**ative and **E**legant

*All your graphic assets, organized and within reach.*

[![License: GPL v3](https://img.shields.io/badge/license-GPL--3.0-3584e4?style=for-the-badge)](COPYING)
[![GNOME](https://img.shields.io/badge/GNOME-51-4a86cf?style=for-the-badge&logo=gnome&logoColor=white)](https://www.gnome.org)
[![Rust](https://img.shields.io/badge/Rust-GTK4%20%C2%B7%20libadwaita-e66100?style=for-the-badge&logo=rust&logoColor=white)](https://gtk-rs.org)
[![Latest release](https://img.shields.io/github/v/release/Gor3pig/Pigoune?style=for-the-badge&label=version&color=9141ac&logo=flatpak&logoColor=white)](https://github.com/Gor3pig/Pigoune/releases/latest)

**English** · [Français](README.fr.md)

[Website](https://gor3pig.github.io/Pigoune/) · [User guide](help/en/README.md) · [Features](#features) · [Principles](#principles) · [Installation](#installation) · [Contributing](#contributing)

<img src="data/screenshots/01.png" alt="The main window of Pigoune" width="860">

</div>

---

## What is Pigoune?

Icons in `Downloads`, logos in an old project folder, an SVG lost somewhere on the desktop…
**Pigoune gathers all of them in a single library**, neatly organized and pleasant to browse.
Your original files are never touched.

## Features

<table>
<tr>
<td width="33%" valign="top">

**Drop**<br>Files and folders, dropped or sent by Open With from Files, in any common format. Duplicates are spotted.

</td>
<td width="33%" valign="top">

**Organize**<br>Collections you can arrange by hand, smart collections, nested tags, favorites, batch renaming, and the author and license of every asset.

</td>
<td width="33%" valign="top">

**Find**<br>Instant search and filters, even among thousands of assets, from the GNOME search too, and by the text inside your images.

</td>
</tr>
<tr>
<td width="33%" valign="top">

**Reuse**<br>Drag, copy, convert, set as wallpaper, or export a whole collection with a table of its credits.

</td>
<td width="33%" valign="top">

**Annotate**<br>Take a screenshot or open any image, add arrows, text, speech bubbles, blur or a logo from your library, then give it a backdrop ready to share, alone or beside a second image; the original is never touched.

</td>
<td width="33%" valign="top">

**Enjoy**<br>Grid, mosaic or list, zoomable preview, animations on hover, trash and undo, and a one-file backup of your library.

</td>
</tr>
</table>

### Find the text in your images

Type *invoice*, and Pigoune finds the screenshot, the scan or the poster where it is written,
including the text you typed in your annotations. Your images are read on your computer only,
nothing is sent anywhere. The option is off until you turn it on, in **Preferences › Behavior ›
Search the Text in Images**. [Learn more](help/en/README.md#text-in-images)

<p align="center"><b><a href="help/en/README.md">Read the user guide →</a></b><br>Everything Pigoune can do, step by step.</p>

## Principles

**Originals never modified** · **Fully local, no account** · **Portable libraries** · **Made for GNOME**

## Installation

### Recommended: Flatpak

Flatpak is the recommended way to install Pigoune. It works on any distribution, the Software app
keeps Pigoune up to date with signed updates, and Pigoune runs in a full sandbox. Prefer it whenever
you can.

Pigoune runs on any Linux distribution that supports Flatpak, on a 64-bit Intel or AMD PC. There
is no version for Windows, macOS or ARM devices. The application is available in 8 languages.

#### 1. Set up Flatpak

Fedora, Linux Mint, Pop!_OS and many other distributions ship Flatpak already. On Ubuntu and a
few others, follow the [official guide for your distribution](https://flathub.org/setup) first,
then restart your computer.

#### 2. Install Pigoune

Open [pigoune.flatpakref](https://gor3pig.github.io/Pigoune/pigoune.flatpakref) with the Software app, or
run this command:

```sh
flatpak install --user https://gor3pig.github.io/Pigoune/pigoune.flatpakref
```

#### 3. Stay up to date

Pigoune is updated like your other apps: the Software app offers each new version, and every update
is signed.

Other ways to get the Flatpak: the `.flatpak` file attached to each
[release](https://github.com/Gor3pig/Pigoune/releases), or your own build, by following
[CONTRIBUTING.md](CONTRIBUTING.md).

### Other formats

Each [release](https://github.com/Gor3pig/Pigoune/releases) also carries an RPM package, a DEB
package and an AppImage. They are secondary choices for people who cannot use Flatpak, which remains
the recommended and best supported format. The RPM and DEB packages are updated with your system once
you have added their signed repository; the AppImage is updated with an AppImage manager.

#### RPM package

For Fedora 44 and later and for openSUSE Tumbleweed, which provide the GTK 4.22 and libadwaita 1.9
that Pigoune needs. openSUSE Leap, RHEL, AlmaLinux and Rocky Linux are too old for it. Add the signed
Pigoune repository to receive updates with the rest of your system:

```sh
sudo curl -fsSL https://gor3pig.github.io/Pigoune/rpm/pigoune.repo -o /etc/yum.repos.d/pigoune.repo
sudo dnf install pigoune
```

On openSUSE Tumbleweed, run `sudo zypper addrepo https://gor3pig.github.io/Pigoune/rpm/pigoune.repo` and then
`sudo zypper install pigoune` instead. You can also download the package from the release and
install it with `sudo dnf install ./pigoune-*.rpm`. On openSUSE, first import the key that signs it with
`sudo rpm --import https://gor3pig.github.io/Pigoune/pigoune-packages.asc`, then run
`sudo zypper install ./pigoune-*.rpm`. A package installed this way does not update itself.

#### DEB package

For Ubuntu 26.04 LTS and later and for Debian testing (and the next stable Debian), which provide the
GTK 4.22 and libadwaita 1.9 that Pigoune needs. Ubuntu 24.04 LTS and Debian 13 are too old for it.
Add the signed Pigoune repository to receive updates with `apt upgrade`:

```sh
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSL https://gor3pig.github.io/Pigoune/pigoune-packages.asc -o /etc/apt/keyrings/pigoune.asc
echo "deb [signed-by=/etc/apt/keyrings/pigoune.asc] https://gor3pig.github.io/Pigoune/apt stable main" | sudo tee /etc/apt/sources.list.d/pigoune.list
sudo apt update
sudo apt install pigoune
```

You can also download the package from the release and install it with
`sudo apt install ./pigoune_*_amd64.deb`; it then does not update itself.

#### AppImage

For most recent 64-bit Intel or AMD distributions, including the ones too old for the packages above:
it carries its own GTK, libadwaita, image decoders, Ghostscript and Tesseract. Download it, make it
executable and run it:

```sh
chmod +x Pigoune-*-x86_64.AppImage
./Pigoune-*-x86_64.AppImage
```

It needs FUSE 3 (the `fusermount3` command, installed on most desktops); without it, start it with
`APPIMAGE_EXTRACT_AND_RUN=1`. It does not appear in the application menu or in the GNOME search and,
unlike the other formats, it decodes images without the extra sandbox.

It does not update itself, and Pigoune never checks for updates, but tools such as
[AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) or
[AppManager](https://github.com/kem-a/AppManager) can find new versions and download only what
changed, thanks to the `.AppImage.zsync` file of each release. These updates are not signed, unlike
those of the Flatpak repository.

### Check a downloaded file

Since version 4.4.0, each package attached to a release carries an attestation: a public proof that it
was built by this repository. It is optional, and useful mostly for the DEB package and the
AppImage, which are not signed themselves. With the [GitHub CLI](https://cli.github.com/) installed and signed in, run
this command on the file you downloaded, for example:

```sh
gh attestation verify pigoune_*_amd64.deb --repo Gor3pig/Pigoune
```

## User guide

The [user guide](help/en/README.md) walks you through everything Pigoune can do. In the app, it
also opens from the main menu or with <kbd>F1</kbd>.

## Contributing

Pigoune is free software and help is welcome: bug reports, ideas, translations and code.
[CONTRIBUTING.md](CONTRIBUTING.md) explains how to build Pigoune and submit a change,
[ARCHITECTURE.md](ARCHITECTURE.md) gives an overview of the code and
[po/README.md](po/README.md) explains how to translate Pigoune.

## License

Pigoune is free software released under the [GNU GPL v3 or later](COPYING).

The icons of collections and annotation tools are from [Phosphor Icons](https://phosphoricons.com), released under the
[MIT license](crates/pigoune-app/icons/LICENSE-phosphor).

The Flatpak and AppImage packages also contain [Ghostscript](https://ghostscript.com), released under
the [GNU AGPL v3](https://www.gnu.org/licenses/agpl-3.0.html), which Pigoune runs as a separate
program to draw PDF, EPS and AI files. In the Flatpak, it is compiled from the official source
archive, whose checksum is pinned in `build-aux/io.github.gor3pig.Pigoune.json`; in the AppImage, it
comes from the Ubuntu packages.

The Flatpak and AppImage packages contain [Tesseract](https://github.com/tesseract-ocr/tesseract) and
its language models, released under the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0),
which Pigoune runs as a separate program to read the text in images.

The cartoon lettering of the speech bubbles is [Comic Neue](https://github.com/crozynski/comicneue),
released under the [SIL Open Font License](data/fonts/LICENSE-comic-neue).
