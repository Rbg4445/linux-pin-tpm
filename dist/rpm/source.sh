#!/bin/bash
# source.sh FOLDER: puts pinguin-*.src.rpm into FOLDER. It holds the last commit and the
# crates of Cargo.lock, so that Copr or the Open Build Service can build it without a network.
# Needs git, cargo, xz and rpm-build.
set -euo pipefail
[ $# = 1 ] && [ -d "$1" ] || { sed -n '2,4s/^# //p' "$0"; exit 1; }
out=$(readlink -f "$1")
cd "$(dirname "$(readlink -f "$0")")/../.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "no version found" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Copr clones as another user than the one that runs this.
git -c safe.directory="$PWD" archive --prefix="pinguin-$version/" HEAD | tar -x -C "$work"
cd "$work/pinguin-$version"
mkdir vendor
cargo vendor --locked vendor/crates >vendor/config.toml
sed -i 's|^directory = .*|directory = "vendor/crates"|' vendor/config.toml
tar -cJf "../pinguin-$version-vendor.tar.xz" vendor
rm -r vendor
cd ..
tar -cJf "pinguin-$version.tar.xz" "pinguin-$version"
{ echo "%global pinguin $version"; cat "pinguin-$version/dist/rpm/pinguin.spec"; } >pinguin.spec
rpmbuild -bs --define "_topdir $work/rpm" --define "_sourcedir $work" --define "_srcrpmdir $out" pinguin.spec
