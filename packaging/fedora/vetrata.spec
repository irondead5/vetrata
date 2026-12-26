Name:           vetrata
Version:        0.1.0
Release:        1%{?dist}
Summary:        Picture and video viewer that shows many files at once

# Vetrata itself is GPL-3.0-or-later; the rest are the Rust libraries built into it
# (see LICENSE.dependencies)
License:        %{shrink:
    GPL-3.0-or-later AND
    (Apache-2.0 OR MIT) AND
    (0BSD OR MIT OR Apache-2.0) AND
    (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT) AND
    (BSD-2-Clause OR Apache-2.0 OR MIT) AND
    BSD-3-Clause AND
    (BSD-3-Clause OR Apache-2.0) AND
    IJG AND
    ISC AND
    MIT AND
    (MIT OR Apache-2.0 OR LGPL-2.1-or-later) AND
    (MIT OR Apache-2.0 OR Zlib) AND
    (MPL-2.0 OR LGPL-2.1-or-later) AND
    Unicode-3.0 AND
    (Unlicense OR MIT)
}
URL:            https://github.com/irondead5/vetrata
Source0:        %{url}/archive/v%{version}/%{name}-%{version}.tar.gz
# Rust dependencies, so that it builds without network. Made by .copr/Makefile
Source1:        %{name}-%{version}-vendor.tar.xz

ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo-rpm-macros
BuildRequires:  desktop-file-utils
BuildRequires:  appstream
BuildRequires:  gettext
BuildRequires:  make
BuildRequires:  pkgconfig(gstreamer-1.0)
BuildRequires:  pkgconfig(gtk4) >= 4.16
BuildRequires:  pkgconfig(lcms2)
BuildRequires:  pkgconfig(libadwaita-1) >= 1.8
BuildRequires:  pkgconfig(libseccomp)

Requires:       glycin-loaders
Requires:       gstreamer1-plugin-gtk4%{?_isa}
Requires:       gstreamer1-plugin-libav%{?_isa}
# TS, VOB and HEVC in MKV (bad); WMV and RealMedia (ugly)
Requires:       gstreamer1-plugins-bad-free%{?_isa}
Requires:       gstreamer1-plugins-base%{?_isa}
Requires:       gstreamer1-plugins-good%{?_isa}
Requires:       gstreamer1-plugins-ugly-free%{?_isa}
Requires:       hicolor-icon-theme
# Fallbacks for pictures that glycin does not know
Recommends:     /usr/bin/ffmpeg
Recommends:     ImageMagick

%description
Vetrata opens many pictures and videos side by side in a single window. Like the
panes of a stained-glass window, every file gets its own tile, and all of them
play at the same time.

%prep
%autosetup -a1
%cargo_prep -v vendor

%build
%cargo_build
%{cargo_license_summary}
%{cargo_license} > LICENSE.dependencies
%{cargo_vendor_manifest}
%make_build data PREFIX=%{_prefix}

%install
%make_install PREFIX=%{_prefix}
rm -r %{buildroot}%{_datadir}/licenses/%{name}
%find_lang %{name}

%check
%cargo_test
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.irondead5.Vetrata.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/io.github.irondead5.Vetrata.metainfo.xml

%files -f %{name}.lang
%license LICENSE LICENSE.dependencies cargo-vendor.txt
%doc README.md
%{_bindir}/%{name}
%{_datadir}/applications/io.github.irondead5.Vetrata.desktop
%{_datadir}/icons/hicolor/*/apps/io.github.irondead5.Vetrata.png
%{_metainfodir}/io.github.irondead5.Vetrata.metainfo.xml

%changelog
* Sat Dec 26 2026 irondead5 <72321617+irondead5@users.noreply.github.com> - 0.1.0-1
- First release
