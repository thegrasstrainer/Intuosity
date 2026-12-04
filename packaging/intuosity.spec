# Intuosity as one RPM, for `rpm-ostree install` (Fedora Kinoite/Silverblue) or `dnf install`.
# Build in a Fedora toolbox from the project folder:
#   sudo dnf install rpm-build cargo rust gcc systemd-rpm-macros
#   mkdir -p ~/rpmbuild/SOURCES
#   git archive --prefix=Intuosity-0.1.0/ -o ~/rpmbuild/SOURCES/Intuosity-0.1.0.tar.gz HEAD
#   rpmbuild -ba packaging/intuosity.spec
# shortcut: cargo downloads crates during %build, so COPR needs "Enable internet access during builds";
# vendor the crates (cargo vendor → Source1) if a build without network is ever needed.

Name:           intuosity
Version:        0.1.0
Release:        1%{?dist}
Summary:        Wacom Intuos4 pad shortcuts and key display labels for KDE Plasma 6
License:        GPL-3.0-only AND CC-BY-SA-4.0
URL:            https://github.com/thegrasstrainer/Intuosity
Source0:        %{url}/archive/v%{version}/Intuosity-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  systemd-rpm-macros
Requires:       /usr/bin/kwriteconfig6
Requires:       systemd-udev

# Release builds carry no debug info, so there is nothing for a -debuginfo package.
%global debug_package %{nil}

%description
A companion app for the Wacom Intuos4 Medium (PTK-640) on KDE Plasma 6. It edits KDE's own
Pad settings (key and ring rebinds), draws labels and icons on the eight key displays, and
starts when the tablet is plugged in.

%prep
%autosetup -n Intuosity-%{version}

# Keep the builder's home and build paths out of the binary (Rust embeds source paths for panic messages).
# The last matching remap wins, so the more specific CARGO_HOME goes second.
%global cargo_env CARGO_HOME="$PWD/.cargo" RUSTFLAGS="--remap-path-prefix=$PWD=/build --remap-path-prefix=$PWD/.cargo=/cargo"

%build
env %{cargo_env} cargo build --release --locked

%install
install -Dm755 target/release/intuosity %{buildroot}%{_bindir}/intuosity
install -Dm644 packaging/70-intuosity.rules %{buildroot}%{_udevrulesdir}/70-intuosity.rules
# The packaging files point at ~/.local/bin for the cargo install; the RPM puts the binary in /usr/bin.
sed 's|^ExecStart=.*|ExecStart=%{_bindir}/intuosity daemon|' packaging/intuosity@.service \
    > intuosity@.service
install -Dm644 intuosity@.service %{buildroot}%{_userunitdir}/intuosity@.service
sed 's|^Exec=.*|Exec=intuosity gui|' packaging/intuosity.desktop > intuosity.desktop
install -Dm644 intuosity.desktop %{buildroot}%{_datadir}/applications/intuosity.desktop
install -d %{buildroot}%{_datadir}/intuosity/icons
install -m644 icons/*.png icons/LICENSE.md %{buildroot}%{_datadir}/intuosity/icons/

%check
env %{cargo_env} cargo test --release --locked

%post
%udev_rules_update

%postun
%udev_rules_update

%files
%license LICENSE icons/LICENSE.md
%doc README.md
%{_bindir}/intuosity
%{_udevrulesdir}/70-intuosity.rules
%{_userunitdir}/intuosity@.service
%{_datadir}/applications/intuosity.desktop
%{_datadir}/intuosity/

%changelog
* Thu Dec 03 2026 thegrasstrainer <thegrasstrainer@users.noreply.github.com> - 0.1.0-1
- First RPM
