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

# Without a namespace of its own this would replace the real files.
[ "$(readlink /proc/self/ns/mnt)" != "$(readlink /proc/$PPID/ns/mnt 2>/dev/null)" ] ||
    { echo "run it without \"inside\""; exit 1; }

PAM=/etc/pam.d
MODULE=pam_linux_pin_tpm.so
for modules in /usr/lib/x86_64-linux-gnu/security /usr/lib/aarch64-linux-gnu/security \
    /usr/lib64/security /usr/lib/security; do
    [ ! -e $modules/pam_unix.so ] || break
done
mount -t tmpfs none /run
mount -t tmpfs -o mode=755 none $modules
mount -t tmpfs -o mode=755 none $PAM
touch $modules/pam_unix.so
built=target/debug/lib$MODULE
[ -e $built ] || built=target/release/lib$MODULE
cp $built $modules/$MODULE
cp $built /run/module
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

start "lines next to ours"
printf 'auth required pam_env.so\nauth required pam_u2f.so cue\nauth include system-auth\n' >$PAM/sudo
cp -a $PAM /run/before
setup enable sudo || fail "enable: $(cat /run/out)"
grep -q 'pam_u2f.so' /run/out && ! grep -q 'pam_env.so' /run/out || fail "does not say what the PIN skips: $(cat /run/out)"
# Someone deleted our line but not the comment; the next line is theirs.
sed -i "/^-auth/d" $PAM/sudo
sed -i '$a -auth sufficient pam_linux_pin_tpm.so' $PAM/sudo
refuses disable sudo
grep -q '^auth required pam_env.so' $PAM/sudo || fail "deleted a line that is not ours"
printf '#auth required %s\nauth include system-auth\n' $MODULE >$PAM/sudo
cp $PAM/sudo /run/before/sudo
setup enable sudo || fail "enable: $(cat /run/out)"
[ "$(count sudo)" = 2 ] || fail "took a comment for our line"
setup disable sudo || fail "disable: $(cat /run/out)"
same "a comment"

start "GNOME"
printf '#%%PAM-1.0\nauth requisite pam_nologin.so\nauth required pam_succeed_if.so user != root quiet_success\n@include common-auth\n' >$PAM/gdm-password
cp $PAM/gdm-password /run/gdm
setup enable gnome || fail "enable: $(cat /run/out)"
grep -q pam_succeed_if /run/out && fail "warns of what the module does itself"
[ "$(grep -vE "linux.pin.tpm" $PAM/gdm-password)" = "$(</run/gdm)" ] || fail "more than our lines changed"
setup disable gnome || fail "disable: $(cat /run/out)"
cmp -s $PAM/gdm-password /run/gdm || fail "not as before"
rm $PAM/gdm-password

start "sudo that wants the password of root"
mkdir -p /run/fake
printf 'auth include system-auth\n' >$PAM/sudo
for case in 'targetpw yes' '!targetpw no' 'env_reset no' 'targetpw,!targetpw no' 'rootpw yes'; do
    printf '#!/bin/sh\necho "    env_reset, %s"\n' "${case% *}" >/run/fake/sudo
    chmod 755 /run/fake/sudo
    PATH=/run/fake:$PATH SUDO_USER=someone SUDO_UID=1000 setup enable sudo || fail "enable: $(cat /run/out)"
    grep -q "root's password\|root'un şifresini" /run/out && got=yes || got=no
    [ $got = "${case#* }" ] || fail "sudo with $case: warned $got"
    setup disable sudo
done

start "check"
# Real files of root look like someone else's in a user namespace.
mkdir -p /etc/systemd # containers may lack it
mount -t tmpfs -o mode=755 none /etc/systemd
mount -t tmpfs -o mode=755 none /usr/local
printf 'auth include system-auth\n' >$PAM/sudo
printf '#!/bin/sh\necho /dev/root\n' >/run/fake/findmnt
printf '#!/bin/sh\n[ "$3 $4" != "linux-pin-tpm-uhid " ] || exit ${PASSKEYS:-1}\n' >/run/fake/systemctl
checks() { env PATH=/run/fake:"$PATH" LC_ALL=C "$@" ./setup.sh check >/run/out 2>&1; }
# disk WORDS: what lsblk says of the disk below /
disk() { printf '#!/bin/sh\nprintf "%s"\n' "$1" >/run/fake/lsblk; chmod 755 /run/fake/*; }
disk 'crypt btrfs\\npart crypto_LUKS\\ndisk \\n'
checks || fail "check finds something: $(cat /run/out)"
grep -q 'disk is encrypted' /run/out || fail "check does not see the encryption: $(cat /run/out)"
disk 'lvm ext4\\ncrypt LVM2_member\\npart crypto_LUKS\\n'
checks || fail "check with LVM: $(cat /run/out)"
disk ''
checks || fail "check: not knowing is no finding: $(cat /run/out)"
grep -q 'cannot tell' /run/out || fail "check claims to know: $(cat /run/out)"
disk 'part btrfs\\ndisk \\n'
! checks && grep -q 'NOT encrypted' /run/out || fail "check misses a plain disk: $(cat /run/out)"
disk 'crypt ext4\\n'
setup enable sudo || fail "enable: $(cat /run/out)"
checks || fail "check with sudo alone: $(cat /run/out)"
! checks PASSKEYS=0 && grep -q 'same PIN' /run/out || fail "check misses one PIN for both: $(cat /run/out)"
mkdir -p /usr/local/bin
for code in 0 2; do
    printf '#!/bin/sh\n[ "$1 $2" = "status --admin" ] && exit %s\n' $code >/usr/local/bin/linux-pin-tpm
    chmod 755 /usr/local/bin/linux-pin-tpm
    checks PASSKEYS=0 || fail "check does not know the administrator PIN: $(cat /run/out)"
done
rm /usr/local/bin/linux-pin-tpm
sed -i '$a auth required pam_u2f.so' $PAM/sudo
! checks && grep -q 'skips pam_u2f.so' /run/out || fail "check misses a second factor: $(cat /run/out)"
sed -i '$d' $PAM/sudo
chmod g+w $PAM/sudo
checks || fail "check: the group of root is root: $(cat /run/out)"
chmod o+w $PAM/sudo
! checks && grep -q "can change: $PAM/sudo\$" /run/out || fail "check misses a file anyone can change: $(cat /run/out)"
rm /run/fake/*

start "a module that does not load"
echo 'auth include system-auth' >$PAM/sudo
echo broken >$modules/$MODULE
refuses enable sudo
rm $modules/$MODULE
refuses enable sudo
[ "$(count sudo)" = 0 ] || fail "enabled without a working module"

for wrong in "" "enable" "enable all" "install all" "install guided x" "install guided passkey" "install passkey x" "uninstall guided" "enable ../../tmp/x" "status sudo" "check x" "packages x" "report x"; do
    # shellcheck disable=SC2086
    refuses $wrong
done
# From here on the whole of setup.sh runs, with stand-ins for what it installs, for
# systemd and for the TPM. Everything it writes to is temporary.
start "installing"
mkdir -p target/release
mount -t tmpfs none target/release
mount -t tmpfs none /usr/local
mkdir -p /etc/systemd # containers may lack it
mount -t tmpfs none /etc/systemd
if [ -d /usr/share/plasma ]; then
    mount -t tmpfs none /usr/share/plasma
    mkdir -p /usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen
    touch /usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen/LockScreen.qml
fi
for file in linux-pin-tpm linux-pin-tpmd linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
    echo "$file" >target/release/$file
done
cp /run/module target/release/lib$MODULE
mkdir -p /run/stubs /run/dev /run/linux-pin-tpm
refuses install # no systemd
mkdir -p /run/systemd/system
echo 'exit 0' >/run/stubs/systemctl
printf 'case "$*" in "-c %%G "*) echo tss ;; *) exec /usr/bin/stat "$@" ;; esac\n' >/run/stubs/stat
sed -i '1i #!/bin/bash' /run/stubs/*
chmod 755 /run/stubs/*
for file in null tpmrm0; do
    touch /run/dev/$file
    mount --bind /dev/null /run/dev/$file
done
python3 -c 'import socket; socket.socket(socket.AF_UNIX).bind("/run/linux-pin-tpm/socket")'
mount --rbind /run/dev /dev
export PATH=/run/stubs:/usr/bin:/bin
unset SUDO_UID
printf 'auth include system-auth\naccount include system-auth\n' | tee $PAM/sudo $PAM/kde >$PAM/polkit-1
cp -a $PAM /run/before

setup install passkey || fail "install passkey: $(cat /run/out)"
same "install passkey"
[ ! -e $modules/$MODULE ] || fail "the PAM module was installed for passkeys only"
[ -e /usr/local/bin/linux-pin-tpm-passkey ] || fail "no passkey program installed"
refuses enable sudo
setup install || fail "install: $(cat /run/out)"
[ -e $modules/$MODULE ] || fail "install did not bring the PAM module"
setup enable sudo || fail "enable: $(cat /run/out)"
# The copy for the settings window needs neither the source nor its folder.
again() { (cd / && /usr/local/bin/linux-pin-tpm-setup "$@") >/run/out 2>&1; }
for what in sudo admin kde passkey; do
    again disable $what || fail "copy: disable $what: $(cat /run/out)"
done
same "the copy"
for what in passkey kde admin sudo; do
    again enable $what || fail "copy: enable $what: $(cat /run/out)"
done
[ "$(count kde) $(count polkit-1) $(count sudo)" = "1 1 1" ] || fail "the copy did not turn everything on"
again install && fail "the copy cannot install"
# Whoever has more turned on keeps it.
setup install passkey || fail "install passkey again: $(cat /run/out)"
[ "$(count sudo)" = 1 ] || fail "install passkey turned sudo off"
[ "$(stat -c %a /usr/local/bin/linux-pin-tpm-setup)" = 755 ] || fail "anyone may change the copy"
# An update sets a PIN only if there is none: a new one makes all passkeys useless.
for answer in 0 2 3 4 127; do
    printf '#!/bin/bash\necho "$1" >>/run/calls\n[ "$1" != status ] || exit %s\n' $answer >target/release/linux-pin-tpm
    : >/run/calls
    SUDO_UID=1000 setup install && done=yes || done=no
    grep -q set-pin /run/calls && set=yes || set=no
    case $answer in 0 | 2) expected="yes no" ;; 4) expected="yes yes" ;; *) expected="no no" ;; esac
    [ "$done $set" = "$expected" ] || fail "update with status $answer: $done $set, $(cat /run/out)"
done
setup uninstall || fail "uninstall: $(cat /run/out)"
same uninstall
left=$(find $modules /usr/local /etc/systemd -name '*pin*tpm*')
[ -z "$left" ] || fail "left behind: $left"

start "distributions"
touch /run/os-release
mount --bind /run/os-release /etc/os-release
for system in 'ID=cachyos ID_LIKE=arch pacman' 'ID=debian ID_LIKE= apt' 'ID=linuxmint ID_LIKE="ubuntu debian" apt' \
    'ID=fedora ID_LIKE= dnf' 'ID=nobara ID_LIKE="rhel centos fedora" dnf' 'ID=opensuse-tumbleweed ID_LIKE="opensuse suse" zypper' 'ID=void ID_LIKE= -'; do
    printf '%s\n%s\n' "${system%% *}" "$(sed 's/^[^ ]* //; s/ [^ ]*$//' <<<"$system")" >/etc/os-release
    setup packages && got=$(cut -d ' ' -f 2 /run/out) || got=-
    [ "$got" = "${system##* }" ] || fail "$system: $got"
done

start "languages"
one=$(awk '/(^|[^a-z])(say|die|tell) "/ && !/\\$/ && gsub(/" "|" \$|"\$bad" "|" >&2/, "&") == 0' setup.sh)
[ -z "$one" ] || fail "only in one language: $one"
words() { env -i PATH="$PATH" "$@" bash ./setup.sh 2>&1 | head -n 1; }
[[ $(words LANG=tr_TR.UTF-8) = kullanım:* ]] || fail "not in Turkish"
[[ $(words LANG=tr_TR.UTF-8 LC_ALL=C.UTF-8) = usage:* ]] || fail "not in English"

[ $failed = 0 ] && echo "setup.sh: all good"
exit $failed
