#!/bin/bash
# Builds pinguin_VERSION_ARCH.deb in the current folder, on Debian 13 or newer or a
# matching Ubuntu. Do not run it as root. Needs:
#   what "./setup.sh packages" prints, and dpkg-dev
set -euo pipefail
here=$PWD
cd "$(dirname "$(readlink -f "$0")")/../.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "no version found" >&2; exit 1; }
arch=$(dpkg --print-architecture)
triplet=$(dpkg-architecture -qDEB_HOST_MULTIARCH)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022
root=$work/root
module=$root/usr/lib/$triplet/security/pam_linux_pin_tpm.so
programs=(linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey)
dist/stage.sh "$root" "/usr/lib/$triplet/security"

# Which packages the programs need. Qt only for the windows, so that servers and
# other desktops can do without.
mkdir "$work/debian"
echo 'Source: pinguin' >"$work/debian/control"
needs() { (cd "$work" && dpkg-shlibdeps -O "$@" 2>/dev/null) | sed 's/^shlibs:Depends=//'; }
depends=$(needs "${programs[@]/#/$root/usr/bin/}" "$module")
windows=$(needs "$root/usr/bin/linux-pin-tpm-dialog")
[ -n "$depends" ] && [ -n "$windows" ]

mkdir "$root/DEBIAN"
cat >"$root/DEBIAN/control" <<CONTROL
Package: pinguin
Version: $version-1
Architecture: $arch
Maintainer: Rbg4445 <Rbg4445@users.noreply.github.com>
Section: admin
Priority: optional
Homepage: https://github.com/Rbg4445/linux-pin-tpm
Installed-Size: $(du -sk "$root/usr" | cut -f 1)
Depends: $depends, bash, systemd, tpm-udev
Recommends: $windows, qml6-module-qtquick, qml6-module-qtquick-window
Description: sign in with a PIN that the TPM 2.0 chip checks (experimental)
 For the lock screens of KDE and GNOME, sudo, administrator windows and passkeys.
 The password keeps working everywhere.
 .
 Installing the package turns nothing on; run linux-pin-tpm-setup for that.
CONTROL
install -m755 dist/deb/preinst dist/deb/postinst dist/deb/prerm dist/deb/postrm "$root/DEBIAN"
dpkg-deb --root-owner-group --build "$root" "$here/pinguin_$version-1_$arch.deb"
