# build.sh calls this with the finished files in %%{stage}. Without that it builds them
# itself from the two archives that source.sh makes, as Copr and the Open Build Service do.
%global debug_package %{nil}
# Qt only for the windows, so that servers and other desktops can do without.
%global __requires_exclude_from ^%{_bindir}/linux-pin-tpm-dialog$

Name: pinguin
Version: %{pinguin}
Release: 1%{?dist}
Summary: Sign in with a PIN that the TPM 2.0 chip checks (experimental)
License: (MIT OR Apache-2.0) AND LGPL-3.0-or-later
URL: https://github.com/Rbg4445/linux-pin-tpm
Requires: bash systemd
%if 0%{?suse_version}
# The group tss and the rule that gives it the chip.
Requires: tpm2-0-tss
Recommends: qt6-declarative-imports
%else
Requires: tpm2-tss
Recommends: qt6-qtdeclarative
%endif
%if %{undefined stage}
Source0: pinguin-%{version}.tar.xz
# The crates of Cargo.lock, since the build has no network.
Source1: pinguin-%{version}-vendor.tar.xz
ExclusiveArch: x86_64 aarch64
BuildRequires: cargo gcc-c++ binutils pkgconf-pkg-config pam-devel systemd-devel systemd-rpm-macros
%if 0%{?suse_version}
BuildRequires: tpm2-0-tss-devel qt6-declarative-devel qt6-declarative-imports
%else
BuildRequires: tpm2-tss-devel qt6-qtdeclarative-devel
%endif
%endif

%description
For the lock screens of KDE and GNOME, sudo, administrator windows and passkeys.
The password keeps working everywhere.

Installing the package turns nothing on; run linux-pin-tpm-setup for that.

%if %{undefined stage}
%prep
%setup -q -a 1
mkdir -p .cargo
cp vendor/config.toml .cargo/config.toml

%build
dist/stage.sh "$PWD/stage" %{_libdir}/security
%endif

%install
cp -a %{?stage}%{!?stage:stage}/. %{buildroot}/

%pre
# The files that ./setup.sh install leaves in /etc and /usr/local come before those of
# the package, so its programs, and their updates, would never run.
if [ -e /etc/systemd/system/linux-pin-tpmd.service ]; then
    cat >&2 <<'TEXT'
PinGuin is already installed with setup.sh. Remove that first, in its folder:
    ./setup.sh uninstall
This also deletes the PINs and makes their passkeys useless, so remove those from the
websites before.
TEXT
    exit 1
fi

%post
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
    # The PAM module and the daemon must fit together.
    systemctl try-restart linux-pin-tpmd.service linux-pin-tpm-uhid.service || :
fi
[ "$1" != 1 ] || cat <<'TEXT'
PinGuin: nothing is turned on yet. As your normal user, run one of these:
    linux-pin-tpm-setup install           # PIN, and the KDE lock screen
    linux-pin-tpm-setup enable gnome      # then, with GNOME instead of KDE
    linux-pin-tpm-setup install passkey   # only passkeys for websites
TEXT

%preun
# PAM must forget the module before its file goes. A line that someone added by hand
# could lock them out, so then the package stays.
[ "$1" != 0 ] || /usr/bin/linux-pin-tpm-setup off

%postun
if [ "$1" = 0 ]; then
    [ ! -d /run/systemd/system ] || systemctl daemon-reload || :
    [ ! -e /var/lib/private/linux-pin-tpm ] ||
        echo 'The PINs are still in /var/lib/private/linux-pin-tpm; without them their passkeys are useless.'
fi

%files
%{_bindir}/linux-pin-tpm*
%{_libdir}/security/pam_linux_pin_tpm.so
/usr/lib/systemd/system/linux-pin-tpm*.service
/usr/lib/systemd/user/linux-pin-tpm*.service
%{_datadir}/applications/linux-pin-tpm-settings.desktop
%{_datadir}/metainfo/io.github.rbg4445.PinGuin.metainfo.xml
%{_datadir}/plasma/shells/org.linux_pin_tpm.lockscreen
/usr/share/doc/pinguin
