# Releasing Pigoune

This page is for maintainers. Contributors do not need it: releases are made by the
maintainer of the repository.

## Branches

Development happens on `dev`: every commit and every push goes there, and the automatic
check runs on it. `main` only changes when a release is made, and always by a fast-forward to
the tip of `dev`, so the two branches hold exactly the same commits and never drift apart.

## Making a release

1. Update the version in `meson.build`, `Cargo.toml` and `packaging/pigoune.spec` (with a new
   `%changelog` entry), run `cargo update -w`, and add the release notes to
   `data/io.github.gor3pig.Pigoune.metainfo.xml.in`, with their French translation. Add the three
   to five points of the new version to `points_of` in `whats_new.rs`, keeping those of the earlier
   versions, and translate them in every language of the interface. A version without points (a
   simple fix) opens no window.
2. Point the screenshot URLs in the metainfo at the new tag, and run `cargo audit` to check
   the dependencies for known vulnerabilities. Dependabot does not watch the programs that the
   Flatpak manifest builds: compare Ghostscript, Leptonica and Tesseract with their latest
   releases, and update their address and `sha256` when a newer one fixes something, above all
   a security problem.
3. Commit on `dev` with the title `Release version X.Y.Z`, as the last commit, and push `dev`.
   Wait for the `Check` run of that commit to pass, then fast-forward `main` with
   `git push origin dev:main` (`main` requires the check to have passed on the commit, which
   is why it must run on `dev` first). Tag the commit with `vX.Y.Z` and push the tag.
4. The release workflow builds the Flatpak package from the tag and attaches it to a draft
   release. Its second job then builds the RPM package (`packaging/pigoune.spec`, in a Fedora
   container), signs it with the key of the package repositories and attaches it too, as does a
   third job for the DEB package (`packaging/build-deb.sh`, in an Ubuntu 26.04 container), which is
   not signed, and a fourth for the AppImage
   (`packaging/build-appimage.sh`, in the same container; it downloads the AppImage runtime
   at a pinned version and checks its `sha256`, to update together when the runtime changes).
   Each of these three jobs starts the package it built with `.github/ci/check-that-it-starts.sh`
   and attaches it only if Pigoune opens its window. The `Version` of the spec must match the tag, which the first
   job checks. Write the release notes there, following the layout below, then publish it.
5. Publishing the release starts the `Website` workflow, which puts the package in the signed
   Flatpak repository at `https://gor3pig.github.io/Pigoune/repo/`, and the DEB and RPM packages in the
   signed APT and RPM repositories at `https://gor3pig.github.io/Pigoune/apt/` and `/rpm/`. Installed
   copies of Pigoune then offer the update. This run starts from the release tag, which is why the
   `github-pages` environment accepts deployments from `main` and from `v*` tags. GitHub Pages
   ignores a second deployment of the same commit, so pushing the release commit to `main`
   does not publish the website: its title must start with `Release version`, and the
   website is published once, when the release is.

## The launch film

The website plays a launch film, one file per language. Both files are attached to a separate
pre-release, `launch-film-2`, so that they never enter the Git history. The `Website` workflow
downloads them with `website/film.sh`, which checks them against `website/film.sha256` and stops the
publication if they are missing or different. A published release cannot be changed: to replace the
film, attach the new files to a new pre-release such as `launch-film-3`, then update the address in
`website/film.sh`, the checksums, and the poster images `website/film-en.webp` and
`website/film-fr.webp`. Its tag must not start with `v`, so that it starts neither the release
workflow nor the publication of the website. Always mark it as a pre-release: the package
repositories are built from the latest release.

The music of the film is under CC BY 4.0: keep its credit under the film on both pages.

## The package repositories

`website/apt-repo.sh` and `website/rpm-repo.sh` build the APT and RPM repositories from the DEB and
RPM packages of the latest release, which the `Website` workflow downloads: `apt-ftparchive` for APT
(suite `stable`, component `main`, `amd64`, a signed `InRelease` and `Release.gpg`) and `createrepo_c`
for RPM (a signed `repomd.xml`, and the RPM itself, which `rpmsign` leaves as it is when the release
workflow has already signed it). They only hold the latest version. The signing key is the one stored in the `PACKAGES_REPO_SIGNING_KEY` secret, separate from the
Flatpak key; its public part is `website/pigoune-packages.asc`. The maintainer keeps an offline backup
of the private key and of its revocation certificate; if the key is ever lost or stolen, create a new
one, publish its public part and ask users to import it again.

## The signing keys

Both signing keys are secrets of two GitHub environments, and not of the whole repository, so that a
workflow started from another branch cannot read them:

- `release`, limited to `v*` tags, for the jobs that sign the Flatpak and RPM packages;
- `github-pages`, limited to `main` and to `v*` tags, for the package repositories.

GitHub never shows a secret again: to replace a key, set it in both environments from the offline
backup. A job that needs a key must name its environment.

## The Flatpak repository

The repository only holds the latest release. `website/flatpak-repo.sh` imports the package
of that release into a new repository and signs it with the key stored in the
`FLATPAK_REPO_SIGNING_KEY` secret. Its public part is `website/pigoune.gpg`, also embedded in
`pigoune.flatpakref` and `pigoune.flatpakrepo`. The maintainer keeps an offline backup of the
private key; if it is ever lost or stolen, a new key must be created and users must install
Pigoune again from the new `.flatpakref` file.

The Flatpak file attached to a release is signed with the same key by `website/signed-bundle.sh`,
in the release workflow: Flatpak refuses to install it without a signature, and the signature
lets it receive the updates of the repository. The workflow installs the file before attaching
it. GitHub locks the files of a release once it is published, so try the four packages of the
draft before publishing: a mistake can then only be fixed in a new version.

## The four packages of a release

Every release carries four packages, and a release is published only when all of them are
attached to the draft: the Flatpak package `pigoune-X.Y.Z.flatpak` (the recommended format),
`pigoune-X.Y.Z-*.rpm`, `pigoune_X.Y.Z_amd64.deb` and `Pigoune-X.Y.Z-x86_64.AppImage`, with its
`Pigoune-X.Y.Z-x86_64.AppImage.zsync` file that AppImage update tools read. The last
job of the release workflow, `complete`, fails when one of them is missing, so a failed
package job must be fixed and rebuilt (see the last section) before publishing.

Each package job also attests its file with `actions/attest`: GitHub signs a public record that ties
the file to this repository, to the commit and to the workflow that built it. `complete` downloads
the four packages from the draft and fails if an attestation is missing or does not match. An
attestation cannot be erased from the public log, and it must describe the file that is
published: never replace a package of the draft by hand, rebuild it with the workflow. Releases up to
4.3.3 have no build attestation.

The DEB and AppImage jobs, like the `Check` workflow, install Rust with
`.github/ci/install-rust.sh`: it downloads the installer at a pinned version and checks its
`sha256`, to update together.

## Release notes layout

The notes of a GitHub release are written in English first, then in French, with the same
content in both languages:

1. A short summary of the release.
2. The changes, grouped under headings such as *New*, *Improved* and *Fixed*.
3. **Install**: Flatpak comes first and is said to be the recommended format: how to set up
   Flatpak if needed, then install Pigoune from
   `https://gor3pig.github.io/Pigoune/pigoune.flatpakref` with Software or with
   `flatpak install --user`. The attached `.flatpak` file remains an alternative. The other
   formats come after it as secondary choices: the attached `.rpm` file is for Fedora 44 and later and openSUSE Tumbleweed
   (added through the signed repository at `/rpm/pigoune.repo` to receive updates, or installed from the
   file with `sudo dnf install ./pigoune-*.rpm`, `zypper install` on openSUSE
   after importing `pigoune-packages.asc` with `rpm --import`, without updates),
   the attached `.deb` file is for Ubuntu 26.04 LTS and later and Debian testing
   (added through the signed repository at `/apt/` to receive updates, or installed from the file with
   `sudo apt install ./pigoune_*_amd64.deb`, without updates), and the attached
   `AppImage` runs on most recent distributions (needs FUSE 3, updated only through an AppImage
   manager such as AppImageUpdate or AppManager).
4. **Update**: installations from the repository update themselves. Remind people who
   installed 1.5 or older from a `.flatpak` file to switch once: uninstall, then install from
   the `.flatpakref` file, keeping libraries and settings.
5. A link to the user guide.

## Rebuilding a package

The release workflow can also be started by hand from the Actions tab, with an existing tag,
to rebuild and attach the Flatpak, RPM, DEB and AppImage packages of that release again. Choose
that same tag under *Use workflow from*: the workflow calls scripts of `.github/ci`, which must
come from the same version.
