#!/bin/bash
# Builds pinguin_VERSION_ARCH.deb in the current folder, on Debian 13 or newer or a
# matching Ubuntu. Do not run it as root. Needs:
#   cargo g++ pkg-config libtss2-dev libpam0g-dev libsystemd-dev qt6-declarative-dev dpkg-dev
set -euo pipefail
[ "$(id -u)" != 0 ] || { echo "do not run this as root" >&2; exit 1; }
here=$PWD
cd "$(dirname "$(readlink -f "$0")")/../.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "no version found" >&2; exit 1; }
arch=$(dpkg --print-architecture)
triplet=$(dpkg-architecture -qDEB_HOST_MULTIARCH)

cargo build --release --locked --workspace
PATH=/usr/lib/qt6/bin:$PATH passkey/dialog/build.sh target/release/linux-pin-tpm-dialog

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022
root=$work/root
units=$root/usr/lib/systemd
box=$root/usr/share/plasma/shells/org.linux_pin_tpm.lockscreen
doc=$root/usr/share/doc/pinguin
programs=(linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey)
for file in "${programs[@]}" linux-pin-tpm-dialog; do
    install -Dm755 "target/release/$file" -t "$root/usr/bin"
done
module=$root/usr/lib/$triplet/security/pam_linux_pin_tpm.so
install -Dm644 target/release/libpam_linux_pin_tpm.so "$module"
strip --strip-unneeded "$root"/usr/bin/* "$module"
install -Dm755 setup.sh "$root/usr/bin/linux-pin-tpm-setup"
sed -i 's/^PACKAGED=no$/PACKAGED=yes/' "$root/usr/bin/linux-pin-tpm-setup"
install -Dm644 dist/linux-pin-tpm{d,-uhid}.service -t "$units/system"
install -Dm644 dist/linux-pin-tpm-{passkey,watch}.service -t "$units/user"
sed -i 's|/usr/local/bin/|/usr/bin/|; s|\(ExecStart=.*-passkey\)$|\1 --dialog /usr/bin/linux-pin-tpm-dialog|' \
    "$units"/*/*.service
install -Dm644 dist/linux-pin-tpm-settings.desktop -t "$root/usr/share/applications"
install -Dm644 kde/metadata.json -t "$box"
install -Dm644 kde/contents/lockscreen/*.qml -t "$box/contents/lockscreen"
install -Dm644 README.md SECURITY.md LICENSE-* -t "$doc"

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
 For the KDE lock screen, sudo, administrator windows and passkeys in browsers.
 The password keeps working everywhere.
 .
 Installing the package turns nothing on; run linux-pin-tpm-setup for that.
CONTROL
install -m755 dist/deb/preinst dist/deb/postinst dist/deb/prerm dist/deb/postrm "$root/DEBIAN"
dpkg-deb --root-owner-group --build "$root" "$here/pinguin_$version-1_$arch.deb"
