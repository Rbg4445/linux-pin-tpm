#!/bin/bash
# stage.sh ROOT MODULE_DIR: builds everything and puts the files of a package into ROOT.
# The .deb and the .rpm share this. Run it in the folder with the source, not as root.
set -euo pipefail
[ "$(id -u)" != 0 ] || { echo "do not run this as root" >&2; exit 1; }
root=$1 units=$1/usr/lib/systemd box=$1/usr/share/plasma/shells/org.linux_pin_tpm.lockscreen
umask 022
cargo build --release --locked --workspace
passkey/dialog/build.sh target/release/linux-pin-tpm-dialog
for file in linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
    install -Dm755 "target/release/$file" -t "$root/usr/bin"
done
install -Dm644 target/release/libpam_linux_pin_tpm.so "$root$2/pam_linux_pin_tpm.so"
strip --strip-unneeded "$root"/usr/bin/* "$root$2/pam_linux_pin_tpm.so"
install -Dm755 setup.sh "$root/usr/bin/linux-pin-tpm-setup"
sed -i 's/^PACKAGED=no$/PACKAGED=yes/' "$root/usr/bin/linux-pin-tpm-setup"
install -Dm644 dist/linux-pin-tpm{d,-uhid}.service -t "$units/system"
install -Dm644 dist/linux-pin-tpm-{passkey,watch}.service -t "$units/user"
sed -i 's|/usr/local/bin/|/usr/bin/|; s|\(ExecStart=.*-passkey\)$|\1 --dialog /usr/bin/linux-pin-tpm-dialog|' \
    "$units"/*/*.service
install -Dm644 dist/linux-pin-tpm-settings.desktop -t "$root/usr/share/applications"
install -Dm644 dist/io.github.rbg4445.PinGuin.metainfo.xml -t "$root/usr/share/metainfo"
install -Dm644 kde/metadata.json -t "$box"
install -Dm644 kde/contents/lockscreen/*.qml -t "$box/contents/lockscreen"
install -Dm644 README.md SECURITY.md LICENSE-* -t "$root/usr/share/doc/pinguin"
