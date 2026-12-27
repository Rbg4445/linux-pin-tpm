#!/bin/bash
# Builds the .rpm in the current folder, on Fedora or openSUSE. Do not run it as root.
# Needs what "./setup.sh packages" prints, and rpm-build.
set -euo pipefail
here=$PWD
cd "$(dirname "$(readlink -f "$0")")/../.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "no version found" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
libdir=$(rpm --eval '%{_libdir}')
dist/stage.sh "$work/root" "$libdir/security"
rpmbuild -bb --define "_topdir $work/rpm" --define "stage $work/root" --define "pinguin $version" dist/rpm/pinguin.spec
cp "$work"/rpm/RPMS/*/pinguin-"$version"-*.rpm "$here/"
