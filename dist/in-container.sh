#!/bin/bash
# Builds the package for the distribution it runs on and CHANGES THE SYSTEM: it installs
# packages and adds a user. Only for containers that are thrown away:
#   docker run --rm -v "$PWD:/source:ro" -v "$PWD/out:/out" debian:13 /source/dist/in-container.sh
# The package gets the name of the distribution, as those for Debian and Ubuntu differ.
set -euo pipefail
[ "$(id -u)" = 0 ] && [ -d /out ] || { sed -n '2,5s/^# //p' "$0"; exit 1; }
cd "$(dirname "$(readlink -f "$0")")/.."
. /etc/os-release
install=$(./setup.sh packages)
install=${install#sudo }
export DEBIAN_FRONTEND=noninteractive
case ${install%% *} in
    apt)
        apt-get -q update
        ${install/ install / install -y } dpkg-dev
        kind=deb ;;
    dnf)
        ${install/ install / install -y } rpm-build
        kind=rpm ;;
    zypper)
        zypper -n refresh
        zypper -n ${install#zypper } rpm-build
        kind=rpm ;;
    *) echo "no package is built for $PRETTY_NAME here" >&2; exit 1 ;;
esac
useradd -m builder
mkdir /work
cp -r . /work/source
chown -R builder /work
cd /work
setpriv --reuid=builder --regid="$(id -g builder)" --init-groups env HOME=/home/builder source/dist/$kind/build.sh
files=(pinguin[-_][0-9]*."$kind")
[ ${#files[@]} = 1 ]
# Fedora puts its own name into the file already.
name=${files[0]}
[[ $name == *.fc[0-9]* ]] || name=${name%.*}.$ID${VERSION_ID:+-$VERSION_ID}.$kind
[ "$ID" != opensuse-tumbleweed ] || name=${files[0]%.*}.tumbleweed.$kind
cp "${files[0]}" "/out/$name"
ls -l /out
