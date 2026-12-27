#!/bin/bash
# Installs linux-pin-tpm, or removes it again. See README.md.
#
# The rule for every step: whenever this stops halfway, logging in with the
# password still works. So files appear complete or not at all, PAM learns about
# the module last, and forgets it first.
set -euo pipefail

# "yes" in the copy that a package installs as linux-pin-tpm-setup. The files
# then belong to the package manager; this only turns things on and off.
PACKAGED=no

BIN=/usr/local/bin
UNIT=/etc/systemd/system/linux-pin-tpmd.service
PACKAGED_UNIT=/usr/lib/systemd/system/linux-pin-tpmd.service
SHELLS=/usr/share/plasma/shells
BOX=org.linux_pin_tpm.lockscreen
KWIN=/etc/systemd/user/plasma-kwin_wayland.service.d/linux-pin-tpm.conf
MODULE=pam_linux_pin_tpm.so
TPM=/dev/tpmrm0
UHID_UNIT=/etc/systemd/system/linux-pin-tpm-uhid.service
WATCH_UNIT=/etc/systemd/user/linux-pin-tpm-watch.service
AGENT_UNIT=/etc/systemd/user/linux-pin-tpm-passkey.service
SETTINGS=/usr/local/share/applications/linux-pin-tpm-settings.desktop
MARK='# linux-pin-tpm: the next line offers the PIN; setup.sh removes both'
# The dash: say nothing if the module is missing.
LINE="-auth sufficient $MODULE"
CREATED='# linux-pin-tpm: this file was created by setup.sh from'

if [ $PACKAGED = yes ]; then
    SELF=linux-pin-tpm-setup
    BIN=/usr/bin
    UNIT=$PACKAGED_UNIT
    UHID_UNIT=/usr/lib/systemd/system/linux-pin-tpm-uhid.service
else
    SELF=./setup.sh
fi

usage() {
    [ $PACKAGED = no ] || cat <<USAGE
usage: linux-pin-tpm-setup <command>

  install             start the daemon, set your PIN, and use it to unlock the
                      KDE screen
  install passkey     the same, but only for websites: passkeys in browsers, and
                      nothing about logging in to this computer changes
  enable  WHERE       use the PIN there: sudo, kde (the lock screen) or admin (the
                      windows that ask before a program acts as administrator)
  disable WHERE       use only the password there
  enable  passkey     offer passkeys behind the PIN to browsers (experimental)
  disable passkey     stop that; the passkeys stay in ~/.local/share/linux-pin-tpm
  off                 turn everything off but keep the PINs
  uninstall           turn everything off and delete all PINs
  status              show what is in use
  report              print what a bug report needs; no names, no PINs

Your password keeps working everywhere.
USAGE
    [ $PACKAGED = yes ] || cat <<USAGE
usage: ./setup.sh <command>

  install             build and install, set your PIN, and use it to unlock the
                      KDE screen; run it again to update
  install passkey     the same, but only for websites: passkeys in browsers, and
                      nothing about logging in to this computer changes
  enable  WHERE       use the PIN there: sudo, kde (the lock screen) or admin (the
                      windows that ask before a program acts as administrator)
  disable WHERE       use only the password there
  enable  passkey     offer passkeys behind the PIN to browsers (experimental)
  disable passkey     stop that; the passkeys stay in ~/.local/share/linux-pin-tpm
  uninstall           undo everything and delete all PINs
  status              show what is in use
  report              print what a bug report needs; no names, no PINs

Your password keeps working everywhere.
USAGE
    exit 2
}

die() { echo "error: $*" >&2; exit 1; }
say() { echo "- $*"; }

module_dir() {
    local dir
    for dir in /usr/lib/x86_64-linux-gnu/security /usr/lib/aarch64-linux-gnu/security \
        /usr/lib64/security /usr/lib/security; do
        [ -e "$dir/pam_unix.so" ] && { echo "$dir"; return; }
    done
    die "no PAM modules found on this system"
}

# put MODE SOURCE TARGET: the target is the old file or the whole new one, even
# if the power fails.
put() {
    local tmp
    mkdir -p "$(dirname "$3")"
    tmp=$(mktemp "$(dirname "$3")/.linux-pin-tpm.XXXXXX")
    if ! { cat "$2" >"$tmp" && chmod "$1" "$tmp" && sync "$tmp" && mv -f "$tmp" "$3"; }; then
        rm -f "$tmp"
        die "cannot write $3"
    fi
}

pam_file() {
    case $1 in
        sudo | sudo-i | kde) echo "/etc/pam.d/$1" ;;
        # The windows that ask before a program may act as administrator.
        admin) echo /etc/pam.d/polkit-1 ;;
        *) usage ;;
    esac
}

# Debian and Ubuntu have a file of its own for sudo -i. Elsewhere it does not exist
# or includes the one for sudo.
own_sudo_i() {
    [ -e /etc/pam.d/sudo-i ] && ! grep -qE '^[^#]*(include|substack)[[:space:]]+sudo([[:space:]]|$)' /etc/pam.d/sudo-i
}

enabled() { grep -qsF "$MODULE" "$(pam_file "$1")"; }

# Without our lines.
stripped() { awk -v mark="$MARK" '$0 == mark { skip = 1; next } skip { skip = 0; next } 1' "$1"; }

enable() {
    local file source tmp
    file=$(pam_file "$1")
    enabled "$1" && { say "$1 already offers the PIN"; return; }
    # A module that cannot be loaded must never get into a PAM file.
    [ -e "$(module_dir)/$MODULE" ] || die "not installed yet; run $SELF install"
    [ -z "$(LD_BIND_NOW=1 LD_PRELOAD="$(module_dir)/$MODULE" /bin/true 2>&1)" ] || die "$MODULE does not load"
    [ -L "$file" ] && die "$file is a link, which another tool manages; not touching it"
    source=$file
    if [ ! -e "$file" ]; then
        source=/usr/lib/pam.d/${file##*/}
        [ -e "$source" ] || die "there is no PAM file for $1"
    fi
    grep -qE '^[[:space:]]*(-?auth|@include)[[:space:]]' "$source" || die "$source looks unusual; not touching it"
    tmp=$(mktemp)
    {
        [ "$source" = "$file" ] || echo "$CREATED $source"
        awk -v mark="$MARK" -v line="$LINE" \
            '!done && /^[ \t]*(-?auth|@include)[ \t]/ { print mark; print line; done = 1 } 1' "$source"
    } >"$tmp"
    put "$(stat -c %a "$source")" "$tmp" "$file"
    rm -f "$tmp"
    say "$1 offers the PIN ($file)"
}

disable() {
    local file source tmp
    file=$(pam_file "$1")
    enabled "$1" || return 0
    tmp=$(mktemp)
    stripped "$file" >"$tmp"
    if grep -qF "$MODULE" "$tmp"; then
        rm -f "$tmp"
        die "$file names $MODULE in a line this script did not write; remove it yourself"
    fi
    source=$(sed -n "1s|^$CREATED ||p" "$file")
    if [ -n "$source" ]; then
        sed -i 1d "$tmp"
    fi
    if [ -n "$source" ] && [ "$(<"$tmp")" = "$(<"$source")" ]; then
        rm -f "$file"
    else
        put "$(stat -c %a "$file")" "$tmp" "$file"
    fi
    rm -f "$tmp"
    say "$1 uses only the password"
}

enable_passkey() {
    [ -S /run/linux-pin-tpm/socket ] || die "not installed yet; run $SELF install"
    if [ $PACKAGED = no ]; then
        copy_passkey
    elif ldd $BIN/linux-pin-tpm-dialog | grep -q 'not found'; then
        die "the PIN window needs Qt 6 (on Arch: qt6-declarative)"
    fi
    systemctl daemon-reload
    systemctl enable --quiet linux-pin-tpm-uhid
    systemctl restart linux-pin-tpm-uhid
    systemctl --global enable --quiet linux-pin-tpm-passkey
    say "browsers can use passkeys with the PIN after you log out and in again"
}

copy_passkey() {
    local file
    for file in linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
        [ -e "target/release/$file" ] || die "not built yet; run this as your normal user"
    done
    # A daemon from before passkeys does not know what the others ask of it.
    [ "$(sha256sum <target/release/linux-pin-tpmd)" = "$(sha256sum <$BIN/linux-pin-tpmd)" ] || die "update first: ./setup.sh install"
    for file in linux-pin-tpm-uhid linux-pin-tpm-passkey linux-pin-tpm-dialog; do
        put 755 "target/release/$file" "$BIN/$file"
    done
    put 644 dist/linux-pin-tpm-uhid.service $UHID_UNIT
    put 644 dist/linux-pin-tpm-passkey.service $AGENT_UNIT
}

disable_passkey() {
    [ -e $UHID_UNIT ] || return 0
    systemctl --global disable --quiet linux-pin-tpm-passkey || true
    systemctl disable --quiet --now linux-pin-tpm-uhid || true
    if [ $PACKAGED = no ]; then
        rm -f $UHID_UNIT $AGENT_UNIT $BIN/linux-pin-tpm-uhid $BIN/linux-pin-tpm-passkey
        systemctl daemon-reload
    fi
    say "browsers no longer see passkeys from here"
}

install_box() {
    [ -e "$SHELLS/org.kde.plasma.desktop/contents/lockscreen/LockScreen.qml" ] || return 1
    [ $PACKAGED = yes ] || copy_box
    # Only for KWin, which starts the lock screen. The desktop keeps its shell.
    printf '[Service]\nEnvironment=PLASMA_DEFAULT_SHELL=%s\n' "$BOX" >"$work/kwin"
    put 644 "$work/kwin" "$KWIN"
}

copy_box() {
    local new
    # A lock screen that starts between the two moves shows Plasma's own.
    new=$(mktemp -d "$SHELLS/.linux-pin-tpm.XXXXXX")
    cp -r kde/metadata.json kde/contents "$new/"
    chmod -R u=rwX,go=rX "$new"
    sync -f "$new"
    rm -rf "${SHELLS:?}/$BOX"
    mv "$new" "$SHELLS/$BOX"
}

check_build() {
    local file bad
    [ ! -e $PACKAGED_UNIT ] || die "already installed by your package manager; use linux-pin-tpm-setup"
    for file in linux-pin-tpm linux-pin-tpmd libpam_linux_pin_tpm.so; do
        [ -e "target/release/$file" ] || die "not built yet; run this as your normal user"
        bad=$(ldd "target/release/$file" | grep 'not found' || true)
        [ -z "$bad" ] || die "missing libraries (on Arch: tpm2-tss):"$'\n'"$bad"
    done
}

# copy_daemon [passkey]
copy_daemon() {
    put 755 target/release/linux-pin-tpm $BIN/linux-pin-tpm
    put 755 target/release/linux-pin-tpmd $BIN/linux-pin-tpmd
    # Without a PIN for this computer there is no need for the PAM module.
    if [ "${1:-}" != passkey ] || [ -e "$(module_dir)/$MODULE" ]; then
        put 755 target/release/libpam_linux_pin_tpm.so "$(module_dir)/$MODULE"
    fi
    put 644 dist/linux-pin-tpmd.service $UNIT
    put 644 dist/linux-pin-tpm-watch.service $WATCH_UNIT
    # Not built where Qt's development files are missing.
    if [ -e target/release/linux-pin-tpm-dialog ]; then
        put 755 target/release/linux-pin-tpm-dialog $BIN/linux-pin-tpm-dialog
        put 644 dist/linux-pin-tpm-settings.desktop $SETTINGS
    fi
}

# do_install [passkey] [guided]
do_install() {
    local uid=${SUDO_UID:-0} only=
    if [ "${1:-}" = passkey ]; then
        only=passkey
        shift
    fi
    [ $PACKAGED = yes ] || check_build
    [ -c "$TPM" ] || die "no TPM 2.0 at $TPM; it may be turned off in the firmware (fTPM, PTT)"
    [ "$(stat -c %G "$TPM")" = tss ] || die "$TPM does not belong to the group tss (on Arch: install tpm2-tss and restart)"

    [ $PACKAGED = yes ] || copy_daemon $only
    systemctl daemon-reload
    systemctl enable --quiet linux-pin-tpmd
    systemctl --global enable --quiet linux-pin-tpm-watch
    systemctl restart linux-pin-tpmd
    for _ in $(seq 50); do
        [ -S /run/linux-pin-tpm/socket ] && break
        sleep 0.1
    done
    systemctl is-active --quiet linux-pin-tpmd || die "the daemon does not start; see: journalctl -u linux-pin-tpmd"
    say "daemon installed and running"

    if [ "$uid" = 0 ]; then
        say "no PIN set, since root has none; run: sudo linux-pin-tpm set-pin --uid UID"
    elif $BIN/linux-pin-tpm status --uid "$uid" >/dev/null 2>&1; then
        say "your PIN is unchanged"
    elif [ "${1:-}" = guided ]; then
        say "a window will help you to choose your PIN"
    else
        echo "Choose a PIN of 6 to 12 digits. It works only on this computer."
        $BIN/linux-pin-tpm set-pin --uid "$uid" || die "no PIN set; run this again to continue"
    fi

    if [ -n "$only" ]; then
        enable_passkey
        echo "Done. To update, run $SELF install passkey again. To use the PIN for this"
        echo "computer as well: $SELF install"
        return
    fi

    if install_box; then
        enable kde
        say "log out and in again to see the PIN box on the lock screen"
    else
        say "Plasma's lock screen was not found, so the PIN is not used anywhere yet"
    fi
    echo "Done. To use the PIN for sudo as well: $SELF enable sudo"
    echo "For the windows that ask for an administrator: $SELF enable admin"
}

do_off() {
    disable_passkey
    disable sudo
    disable sudo-i
    disable admin
    disable kde
    # A "required" line someone added by hand would lock them out.
    local others
    others=$(grep -lsF "$MODULE" /etc/pam.d/* /etc/pam.conf /usr/lib/pam.d/* || true)
    [ -z "$others" ] || die "still used by these files; remove the lines yourself first:"$'\n'"$others"
    rm -f "$KWIN"
    rmdir "$(dirname "$KWIN")" 2>/dev/null || true
    [ ! -e $UNIT ] || systemctl disable --quiet --now linux-pin-tpmd || true
    systemctl --global disable --quiet linux-pin-tpm-watch 2>/dev/null || true
}

do_uninstall() {
    do_off
    [ ! -e $UNIT ] || systemctl clean --what=state linux-pin-tpmd ||
        say "could not delete /var/lib/private/linux-pin-tpm"
    if [ $PACKAGED = yes ]; then
        say "everything is off and all PINs are deleted; now remove the package"
        return
    fi
    rm -rf "${SHELLS:?}/$BOX"
    if [ -e $UNIT ]; then
        rm -f $UNIT $WATCH_UNIT
        systemctl daemon-reload
    fi
    rm -f "$(module_dir)/$MODULE" $BIN/linux-pin-tpm $BIN/linux-pin-tpmd $BIN/linux-pin-tpm-dialog $SETTINGS
    # Left over if the power failed while installing.
    rm -rf "$(module_dir)"/.linux-pin-tpm.?????? $BIN/.linux-pin-tpm.?????? \
        /etc/pam.d/.linux-pin-tpm.?????? /etc/systemd/system/.linux-pin-tpm.?????? \
        "$(dirname $SETTINGS)"/.linux-pin-tpm.?????? "$SHELLS"/.linux-pin-tpm.??????
    say "removed, together with all PINs"
}

do_status() {
    local service
    systemctl is-active --quiet linux-pin-tpmd && say "daemon: running" || say "daemon: not running"
    for service in kde sudo admin; do
        enabled $service && say "$service: PIN or password" || say "$service: password only"
    done
    systemctl is-active --quiet linux-pin-tpm-uhid && say "passkeys: offered to browsers" || say "passkeys: off"
    [ ! -x $BIN/linux-pin-tpm ] || $BIN/linux-pin-tpm status --uid "${SUDO_UID:-$(id -u)}" || true
}

do_report() {
    local vendor=/sys/class/dmi/id
    echo "linux-pin-tpm: $($BIN/linux-pin-tpm --version 2>/dev/null || echo unknown version)"
    echo "system: $(. /etc/os-release; echo "$PRETTY_NAME"), Linux $(uname -r)"
    echo "computer: $(cat $vendor/sys_vendor $vendor/product_name 2>/dev/null | paste -sd ' ')"
    echo "plasma: $(plasmashell --version 2>/dev/null | cut -d ' ' -f 2 || true)"
    echo "polkit: $(pkexec --version 2>/dev/null || true)"
    echo "tpm: $(TSS2_LOG=all+none $BIN/linux-pin-tpmd --show-tpm 2>&1 | head -n 2 | paste -sd ';' || true)"
    do_status
    echo "log since the last start:"
    journalctl -b -u linux-pin-tpmd -u linux-pin-tpm-uhid -o cat --no-pager 2>/dev/null | tail -n 20 || true
}

[ $PACKAGED = yes ] || cd "$(dirname "$(readlink -f "$0")")"
command=${1:-}
case $command in
    # "guided": the window asks for the first PIN, not the terminal.
    install)
        case $* in
            install | "install guided" | "install passkey" | "install passkey guided") ;;
            *) usage ;;
        esac
        ;;
    uninstall | off) [ $# = 1 ] || usage ;;
    enable | disable) [ $# = 2 ] || usage; [ "$2" = passkey ] || pam_file "$2" >/dev/null ;;
    status) [ $# = 1 ] || usage; do_status; exit ;;
    report) [ $# = 1 ] || usage ;;
    *) usage ;;
esac

if [ "$(id -u)" != 0 ]; then
    # Not as root: building runs code from all dependencies.
    if [ "$PACKAGED $command" = "no install" ]; then
        cargo build --release --locked --workspace
        if ! passkey/dialog/build.sh target/release/linux-pin-tpm-dialog 2>/dev/null; then
            rm -f target/release/linux-pin-tpm-dialog
            [ "${2:-}" != passkey ] || die "passkeys need Qt 6, its development files and a C++ compiler"
            say "without the window for PIN settings, which needs Qt 6 and its development files"
        fi
    fi
    if [ "$PACKAGED $command ${2:-}" = "no enable passkey" ]; then
        cargo build --release --locked --workspace
        passkey/dialog/build.sh target/release/linux-pin-tpm-dialog
    fi
    window=$BIN/linux-pin-tpm-dialog
    [ $PACKAGED = yes ] || window=target/release/linux-pin-tpm-dialog
    if [[ "$*" = install || "$*" = "install passkey" ]] && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] && [ -e "$window" ] &&
        ! ldd "$window" | grep -q 'not found' && ! $BIN/linux-pin-tpm status >/dev/null 2>&1; then
        sudo -- "$(readlink -f "$0")" "$@" guided
        $BIN/linux-pin-tpm welcome || true
        $BIN/linux-pin-tpm status >/dev/null 2>&1 ||
            say "no PIN set yet; run linux-pin-tpm welcome, or: sudo linux-pin-tpm set-pin --uid $(id -u)"
        exit
    fi
    exec sudo -- "$(readlink -f "$0")" "$@"
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022
exec 9>/run/linux-pin-tpm-setup.lock
flock -n 9 || die "setup.sh is already running"
case $command in
    install) do_install "${@:2}" ;;
    uninstall | off | report) "do_$command" ;;
    *)
        if [ "$2" = passkey ]; then "${command}_passkey"; else "$command" "$2"; fi
        [ "$command $2" != "enable sudo" ] || ! own_sudo_i || enable sudo-i
        [ "$command $2" != "disable sudo" ] || disable sudo-i
        ;;
esac
