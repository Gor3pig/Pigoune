%global debug_package %{nil}

Name:           pigoune
Version:        4.5.1
Release:        1%{?dist}
Summary:        Organize, find and reuse your graphic assets
License:        GPL-3.0-or-later AND MIT AND OFL-1.1
URL:            https://gor3pig.github.io/Pigoune/
Source0:        pigoune-%{version}.tar.gz

BuildRequires:  meson >= 1.5.0
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  blueprint-compiler
BuildRequires:  gettext
BuildRequires:  desktop-file-utils
BuildRequires:  appstream
BuildRequires:  pkgconfig(gtk4) >= 4.22
BuildRequires:  pkgconfig(libadwaita-1) >= 1.9
BuildRequires:  pkgconfig(glib-2.0)
BuildRequires:  pkgconfig(libseccomp)
BuildRequires:  pkgconfig(lcms2)
BuildRequires:  pkgconfig(fontconfig)

Requires:       gtk4 >= 4.22
Requires:       libadwaita >= 1.9
Requires:       glycin-loaders
Requires:       bubblewrap
Requires:       adwaita-icon-theme
Recommends:     ghostscript
Recommends:     /usr/bin/tesseract
Recommends:     tesseract-langpack-deu
Recommends:     tesseract-langpack-eng
Recommends:     tesseract-langpack-fra
Recommends:     tesseract-langpack-ita
Recommends:     tesseract-langpack-nld
Recommends:     tesseract-langpack-pol
Recommends:     tesseract-langpack-por
Recommends:     tesseract-langpack-spa
Recommends:     tesseract-ocr-traineddata-deu
Recommends:     tesseract-ocr-traineddata-eng
Recommends:     tesseract-ocr-traineddata-fra
Recommends:     tesseract-ocr-traineddata-ita
Recommends:     tesseract-ocr-traineddata-nld
Recommends:     tesseract-ocr-traineddata-pol
Recommends:     tesseract-ocr-traineddata-por
Recommends:     tesseract-ocr-traineddata-spa

%description
Pigoune is a GNOME application that keeps your icons, logos and
illustrations in a local library: import them, find them again, tag and
group them, convert them, annotate screenshots and reuse them anywhere.
Everything stays on your computer.

%prep
%autosetup -n pigoune-%{version}

%build
%meson
meson configure %{_vpath_builddir} -Dbuildtype=release
%meson_build

%install
%meson_install
%find_lang pigoune

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.gor3pig.Pigoune.desktop
appstreamcli validate --no-net %{buildroot}%{_datadir}/metainfo/io.github.gor3pig.Pigoune.metainfo.xml

%files -f pigoune.lang
%license COPYING
%{_bindir}/pigoune
%{_datadir}/applications/io.github.gor3pig.Pigoune.desktop
%{_datadir}/metainfo/io.github.gor3pig.Pigoune.metainfo.xml
%{_datadir}/icons/hicolor/*/apps/io.github.gor3pig.Pigoune.png
%{_datadir}/fonts/comic-neue/
%{_datadir}/licenses/io.github.gor3pig.Pigoune/
%{_datadir}/glib-2.0/schemas/io.github.gor3pig.Pigoune.gschema.xml
%{_datadir}/gnome-shell/search-providers/io.github.gor3pig.Pigoune.search-provider.ini
%{_datadir}/dbus-1/services/io.github.gor3pig.Pigoune.service
%{_datadir}/dbus-1/services/io.github.gor3pig.Pigoune.SearchProvider.service

%changelog
* Sat Jan 02 2027 Pigoune maintainers - 4.5.1-1
- Package built from the upstream release, see the release notes on GitHub

* Fri Jan 01 2027 Pigoune maintainers - 4.5.0-1
- Package built from the upstream release, see the release notes on GitHub

* Thu Dec 31 2026 Pigoune maintainers - 4.4.0-1
- Package built from the upstream release, see the release notes on GitHub

* Tue Dec 29 2026 Pigoune maintainers - 4.3.3-1
- Package built from the upstream release, see the release notes on GitHub

* Tue Dec 29 2026 Pigoune maintainers - 4.3.2-1
- Package built from the upstream release, see the release notes on GitHub

* Mon Dec 28 2026 Pigoune maintainers - 4.3.1-1
- Package built from the upstream release, see the release notes on GitHub

* Sun Dec 27 2026 Pigoune maintainers - 4.3.0-1
- Package built from the upstream release, see the release notes on GitHub

* Sat Dec 26 2026 Pigoune maintainers - 4.2.0-1
- Package built from the upstream release, see the release notes on GitHub

* Fri Dec 25 2026 Pigoune maintainers - 4.1.1-1
- Package built from the upstream release, see the release notes on GitHub

* Tue Dec 22 2026 Pigoune maintainers - 4.1.0-1
- Package built from the upstream release, see the release notes on GitHub

* Mon Dec 21 2026 Pigoune maintainers - 4.0.1-1
- Package built from the upstream release, see the release notes on GitHub

* Mon Dec 21 2026 Pigoune maintainers - 4.0.0-1
- Package built from the upstream release, see the release notes on GitHub

* Sat Dec 19 2026 Pigoune maintainers - 3.6.4-1
- Package built from the upstream release, see the release notes on GitHub

* Fri Dec 18 2026 Pigoune maintainers - 3.6.3-1
- Package built from the upstream release, see the release notes on GitHub

* Fri Dec 18 2026 Pigoune maintainers - 3.6.2-1
- Package built from the upstream release, see the release notes on GitHub

* Fri Dec 18 2026 Pigoune maintainers - 3.6.1-1
- Package built from the upstream release, see the release notes on GitHub
