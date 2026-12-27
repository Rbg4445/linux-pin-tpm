#!/bin/bash
# Checks what setup.sh does to PAM files, with the layouts of several systems.
# It works on copies: in a namespace of its own, where /etc/pam.d, /run and the
# folder with the PAM modules are temporary. Build first: cargo build --workspace
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")/.."
if [ "${1:-}" != inside ]; then
    # As root (CI) or, where the system allows it, as anyone.
    [ "$(id -u)" = 0 ] && user=() || user=(--user --map-root-user)
    exec unshare "${user[@]}" --mount --propagation private -- "$PWD/tests/setup.sh" inside
fi

PAM=/etc/pam.d
MODULE=pam_linux_pin_tpm.so
for modules in /usr/lib/x86_64-linux-gnu/security /usr/lib/aarch64-linux-gnu/security \
    /usr/lib64/security /usr/lib/security; do
    [ ! -e $modules/pam_unix.so ] || break
done
mount -t tmpfs none /run
mount -t tmpfs none $modules
mount -t tmpfs none $PAM
touch $modules/pam_unix.so
built=target/debug/lib$MODULE
[ -e $built ] || built=target/release/lib$MODULE
cp $built $modules/$MODULE
[ -z "$(ls $PAM)" ] || { echo "not isolated"; exit 1; }

failed=0
fail() { echo "FAILED: $*"; failed=1; }
setup() { ./setup.sh "$@" >/run/out 2>&1; }
refuses() { setup "$@" && fail "setup.sh $* should refuse" || true; }
count() { grep -csF "$MODULE" "$PAM/$1" || true; }
# system FILE...: fresh files, each "auth" part as that system ships it.
start() { rm -rf ${PAM:?}/* /run/before; echo "== $1"; }
same() { diff -r /run/before $PAM || fail "$1: files differ after turning it off"; }
# The PIN comes before every other way to log in, and nothing else changed.
first() {
    local line
    line=$(grep -m1 -E '^(-?auth|@include)' "$PAM/$1")
    [ "$line" = "-auth sufficient $MODULE" ] || fail "$1: first is '$line'"
    diff <(grep -vE "linux.pin.tpm" "$PAM/$1") "/run/before/$1" || fail "$1: other lines changed"
}

start Arch
printf '#%%PAM-1.0\nauth\t\tinclude\t\tsystem-auth\naccount\t\tinclude\t\tsystem-auth\nsession\t\tinclude\t\tsystem-auth\n' >$PAM/sudo
cp $PAM/sudo $PAM/polkit-1
chmod 640 $PAM/sudo
cp -a $PAM /run/before
setup enable sudo && setup enable admin || fail "enable: $(cat /run/out)"
first sudo
first polkit-1
[ ! -e $PAM/sudo-i ] || fail "sudo-i appeared"
[ "$(stat -c %a $PAM/sudo)" = 640 ] || fail "the mode of sudo changed"
setup enable sudo
[ "$(count sudo)" = 1 ] || fail "enabled twice: $(count sudo) lines"
setup disable sudo && setup disable admin || fail "disable: $(cat /run/out)"
same Arch
setup disable sudo || fail "disabling twice"

start Debian
printf '#%%PAM-1.0\n\nsession    required   pam_limits.so\n\n@include common-auth\n@include common-account\n@include common-session-noninteractive\n' >$PAM/sudo
sed 's/-noninteractive//' $PAM/sudo >$PAM/sudo-i
cp -a $PAM /run/before
setup enable sudo || fail "enable: $(cat /run/out)"
first sudo
first sudo-i
setup disable sudo || fail "disable: $(cat /run/out)"
same Debian

start Fedora
printf '#%%PAM-1.0\nauth       include      system-auth\naccount    include      system-auth\n' >$PAM/sudo
printf '#%%PAM-1.0\nauth       include      sudo\naccount    include      sudo\nsession    include      sudo\n' >$PAM/sudo-i
cp -a $PAM /run/before
setup enable sudo || fail "enable: $(cat /run/out)"
first sudo
[ "$(count sudo-i)" = 0 ] || fail "sudo -i would ask for the PIN twice"
setup disable sudo
same Fedora

start "files to keep away from"
echo 'auth include system-auth' >/run/real
ln -s /run/real $PAM/sudo
refuses enable sudo
[ "$(cat /run/real)" = 'auth include system-auth' ] || fail "wrote through a link"
rm $PAM/sudo
echo 'account include system-auth' >$PAM/sudo
refuses enable sudo
printf 'auth required %s\n' $MODULE >$PAM/sudo
refuses disable sudo
refuses off
[ "$(cat $PAM/sudo)" = "auth required $MODULE" ] || fail "changed a line it did not write"

start "a module that does not load"
echo 'auth include system-auth' >$PAM/sudo
echo broken >$modules/$MODULE
refuses enable sudo
rm $modules/$MODULE
refuses enable sudo
[ "$(count sudo)" = 0 ] || fail "enabled without a working module"

for wrong in "" "enable" "enable all" "install all" "install guided x" "uninstall guided" "enable ../../tmp/x" "status sudo" "report x"; do
    # shellcheck disable=SC2086
    refuses $wrong
done
[ $failed = 0 ] && echo "setup.sh: all good"
exit $failed
