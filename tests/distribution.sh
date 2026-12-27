#!/bin/bash
# Tries everything on the distribution it runs on, and CHANGES THE SYSTEM: it installs
# packages and adds a user. Only for containers that are thrown away. Run it as root:
#   tests/distribution.sh --in-a-container
set -euo pipefail
[ "${1:-}" = --in-a-container ] && [ "$(id -u)" = 0 ] || { sed -n '2,4s/^# //p' "$0"; exit 1; }
cd "$(dirname "$(readlink -f "$0")")/.."
. /etc/os-release
step() { echo "::group::$1"; }
end() { echo "::endgroup::"; }

step "packages that setup.sh names"
install=$(./setup.sh packages)
echo "$install"
install=${install#sudo }
tool=${install%% *}
export DEBIAN_FRONTEND=noninteractive
case $tool in
    pacman)
        pacman -Syu --noconfirm
        install=${install/ --needed / --needed --noconfirm } extra='swtpm tpm2-tools base-devel git' ;;
    apt)
        apt-get -q update
        install=${install/ install / install -y } extra='swtpm tpm2-tools dpkg-dev python3 git' ;;
    dnf) install=${install/ install / install -y } extra='swtpm tpm2-tools rpm-build util-linux diffutils python3 git' ;;
    zypper)
        zypper -n refresh
        install="zypper -n ${install#zypper }" extra='swtpm tpm2.0-tools rpm-build util-linux diffutils python3 git gawk' ;;
esac
$install
# These are only for the tests.
case $tool in
    pacman) pacman -S --needed --noconfirm $extra ;;
    apt) apt-get install -y $extra ;;
    dnf) dnf install -y $extra ;;
    zypper) zypper -n install --force-resolution $extra ;; # the container has busybox-diffutils
esac
end

useradd -m tester
work=/work # not in /tmp: tests/pam.py has one of its own
mkdir $work
cp -a . "$work/source"
chown -R tester "$work"
cd "$work/source"
as_tester() { setpriv --reuid=tester --regid="$(id -g tester)" --init-groups env HOME=/home/tester "$@"; }

step "build and tests"
as_tester cargo --version
as_tester env TSS2_LOG=all+none cargo test --locked --workspace
as_tester cargo build --locked --workspace
as_tester passkey/dialog/build.sh "$work/dialog"
end
step "login files (tests/setup.sh)"; tests/setup.sh; end
step "logins (tests/pam.py)"; tests/pam.py; end

step "package"
chown -R tester $work # the tests above ran as root
as_tester mkdir "$work/package"
cd "$work/package"
case $tool in
    pacman)
        as_tester cp ../source/dist/arch/* .
        # The files here, not the last release.
        as_tester git config --global --add safe.directory '*'
        as_tester git config --global user.name tester
        as_tester git config --global user.email tester@localhost
        (cd ../source && as_tester git checkout -q -B here && as_tester git add -A && as_tester git commit -q --allow-empty -m here)
        as_tester sed -i "s|git+\$url.git#tag=v\$pkgver|git+file://$work/source#branch=here|" PKGBUILD
        as_tester makepkg --noconfirm --nocheck
        add="pacman -U --noconfirm" remove="pacman -R --noconfirm pinguin"
        ;;
    apt) as_tester ../source/dist/deb/build.sh; add="apt-get install -y" remove="apt-get purge -y pinguin" ;;
    dnf) as_tester ../source/dist/rpm/build.sh; add="dnf install -y" remove="dnf remove -y pinguin" ;;
    zypper) as_tester ../source/dist/rpm/build.sh; add="zypper -n install --allow-unsigned-rpm" remove="zypper -n remove pinguin" ;;
esac
files=("$PWD"/pinguin[-_][0-9]*)
ls -l "${files[@]}"
[ ${#files[@]} = 1 ]
state() { (cd / && find etc/pam.d usr/lib/pam.d -type f -exec sha256sum {} + 2>/dev/null | sort -k2) || true; }
$add "${files[0]}"
state >"$work/before" # the package may bring pam or sudo along
for program in linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
    ! ldd "/usr/bin/$program" | grep "not found"
done
module=$(find /usr/lib /usr/lib64 -name pam_linux_pin_tpm.so | head -1)
[ -e "$(dirname "$module")/pam_unix.so" ] || { echo "the module is not beside the others: $module"; exit 1; }
python3 -c 'import ctypes, sys; ctypes.CDLL(sys.argv[1]).pam_sm_authenticate' "$module"
linux-pin-tpm-setup status || [ $? = 4 ] || [ $? = 3 ]
getent group tss || { echo "no group tss"; exit 1; }
grep -rlE 'tpmrm' /usr/lib/udev/rules.d | grep . || { echo "no rule that gives the TPM to tss"; exit 1; }
$remove
state | diff "$work/before" -
[ ! -e /usr/bin/linux-pin-tpm ] && [ ! -e "$module" ]
end
echo "$PRETTY_NAME: all good"
