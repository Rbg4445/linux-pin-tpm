#!/bin/bash
# Installs and removes the finished package from /out on a fresh system, with nothing but
# what the package itself asks for. CHANGES THE SYSTEM; only for throw-away containers:
#   docker run --rm -v "$PWD/dist:/dist:ro" -v "$PWD/out:/out:ro" debian:13 /dist/try-package.sh
set -euo pipefail
[ "$(id -u)" = 0 ] && [ -d /out ] || { sed -n '2,4s/^# //p' "$0"; exit 1; }
. /etc/os-release
export DEBIAN_FRONTEND=noninteractive
files=(/out/pinguin*)
[ ${#files[@]} = 1 ]
has_libraries() {
    local program libraries
    for program; do
        libraries=$(LC_ALL=C ldd "/usr/bin/$program")
        ! grep "not found" <<<"$libraries" || { echo "$program lacks libraries"; exit 1; }
    done
}
case $ID in
    debian | ubuntu)
        apt-get -q update
        # Only the window needs what is recommended; small images leave that out.
        apt-get install -y --no-install-recommends "${files[0]}"
        has_libraries linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey
        # apt only looks at them for a package that is not there yet, and Ubuntu's leaves
        # them out without a word if they need a newer version of something installed.
        apt-get purge -y pinguin
        apt-get upgrade -y
        add="apt-get install -y --install-recommends" remove="apt-get purge -y pinguin" ;;
    fedora) add="dnf install -y" remove="dnf remove -y pinguin" ;;
    opensuse*) zypper -n refresh; add="zypper -n install --allow-unsigned-rpm" remove="zypper -n remove pinguin" ;;
esac
$add "${files[0]}"
has_libraries linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog
linux-pin-tpm --version
grep -q '^PACKAGED=yes$' /usr/bin/linux-pin-tpm-setup
getent group tss
# Nothing is on yet, and nothing is left afterwards.
! grep -rl linux_pin_tpm /etc/pam.d /usr/lib/pam.d 2>/dev/null
$remove
[ ! -e /usr/bin/linux-pin-tpm ] && [ -z "$(find /usr/lib /usr/lib64 -name 'pam_linux_pin_tpm.so')" ]
echo "$PRETTY_NAME: ${files[0]##*/} installs and leaves again"
