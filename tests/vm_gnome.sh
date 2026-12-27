# The part of tests/vm.sh that uses GNOME's own lock screen, with a keyboard and a
# screen that only the virtual machine has. Read by it, not a program of its own.
shots=${SHOTS:-$work}
mkdir -p "$shots"

# monitor COMMAND...: tells qemu, one after the other.
monitor() {
    python3 - "$work/monitor" "$@" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX)
s.settimeout(20)
s.connect(sys.argv[1])
def answer():
    text = b""
    while not text.endswith(b"(qemu) "):
        text += s.recv(4096)
answer()
for command in sys.argv[2:]:
    s.sendall(command.encode() + b"\n")
    answer()
    time.sleep(0.15)
PY
}
# keys TEXT: types it, then Enter.
keys() {
    local i all=()
    for ((i = 0; i < ${#1}; i++)); do
        case ${1:i:1} in ' ') all+=("sendkey spc") ;; *) all+=("sendkey ${1:i:1}") ;; esac
    done
    monitor "${all[@]}" "sendkey ret"
}
shot() { monitor "screendump $work/shot.png -f png" && cp "$work/shot.png" "$shots/$system-$1.png" || echo "no picture of $1"; }
ok() { echo "ok     $1"; }
bad() { echo "FAILED $1"; failed=1; shot "failed-${1//[^a-zA-Z0-9]/-}"; root 'journalctl -b --no-pager -o short-monotonic | grep -iE "gdm|pin.tpm|avc|gnome-shell" | tail -40' || true; }
session() { root "loginctl list-sessions --no-legend | awk '\$3 == \"tester\" && \$4 == \"seat0\" { print \$1; exit }'" 2>/dev/null || true; }
locked() { root "loginctl show-session '$(session)' -p LockedHint --value" 2>/dev/null || true; }
# until SECONDS WANTED COMMAND...: whether it says that in time.
until_says() {
    local end=$((SECONDS + $1)) wanted=$2
    shift 2
    while [ $SECONDS -lt $end ]; do
        [ "$("$@")" != "$wanted" ] || return 0
        sleep 1
    done
    return 1
}
accepted() { root 'journalctl -b --no-pager | grep -c "gdm-password.*PIN accepted for tester"' 2>/dev/null || true; }
lock() {
    root "loginctl lock-session $(session)"
    until_says 20 yes locked || { bad "the screen does not lock"; return 1; }
    sleep 3
    monitor "sendkey ret" # from the clock to the question
    sleep 4
}
unlocks() { if until_says 20 no locked; then ok "$1"; else bad "$1"; root "loginctl unlock-session $(session)"; fi; }
stays() { sleep 6; if [ "$(locked)" = yes ]; then ok "$1"; else bad "$1"; fi; }

step "installing GNOME"
root bash -s <<'TEXT'
set -euo pipefail
rm /etc/systemd/system/getty@tty1.service.d/login.conf /home/tester/.bash_profile
if [ -e /usr/bin/dnf ]; then
    dnf install -y -q --setopt=install_weak_deps=False gdm gnome-shell gnome-session-wayland-session mesa-dri-drivers >/dev/null 2>&1 ||
        dnf install -y -q gdm gnome-shell mesa-dri-drivers
elif [ -e /usr/bin/zypper ]; then
    zypper -qn install --no-recommends gdm gnome-shell gnome-session-wayland Mesa-dri >/dev/null
else
    DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends gdm3 gnome-shell gnome-session >/dev/null 2>&1
fi
gnome-shell --version
TEXT
# login yes|no: whether tester is logged in when the machine starts.
login() {
    root bash -s "$1" <<'TEXT'
set -eu
for file in /etc/gdm3/daemon.conf /etc/gdm3/custom.conf /etc/gdm/custom.conf; do
    [ ! -e "${file%/*}" ] || at=$file
    [ ! -e "$file" ] || break
done
[ "$1" = yes ] && on=true || on=false
printf '[daemon]\nAutomaticLoginEnable=%s\nAutomaticLogin=tester\n' $on >"$at"
[ ! -e /etc/sysconfig/displaymanager ] || sed -i "s/^DISPLAYMANAGER_AUTOLOGIN=.*/DISPLAYMANAGER_AUTOLOGIN=\"$([ $on = false ] || echo tester)\"/" /etc/sysconfig/displaymanager
systemctl set-default graphical.target 2>/dev/null
systemctl enable gdm 2>/dev/null || systemctl enable gdm3 2>/dev/null || true
TEXT
    root 'systemctl reboot' || true
    sleep 8
    answers
}
login yes
there() { [ -z "$(session)" ] || echo yes; }
if ! until_says 90 yes there; then
    bad "GNOME starts"
    exit 1
fi
sleep 15
shot desktop

step "GNOME's lock screen"
lock || exit 1
shot before
keys "correct horse"
unlocks "before: the password"

root 'linux-pin-tpm-setup enable gnome'
lock || exit 1
shot question
keys 493817
unlocks "the PIN"
[ "$(accepted)" = 1 ] && ok "the log says that it was the PIN" || bad "the log does not name the PIN"
lock
keys "correct horse"
unlocks "the password at the PIN's question"
lock
keys 860251
stays "a wrong PIN opens nothing"
shot wrong
keys "correct horse"
unlocks "then the password"
root 'systemctl stop linux-pin-tpmd'
lock
keys 493817
stays "no daemon: the PIN opens nothing"
keys "correct horse"
unlocks "no daemon: the password works"
root 'systemctl start linux-pin-tpmd'

step "GDM's login screen"
login no
sleep 30
monitor "sendkey ret" # the only user in the list
sleep 5
shot login
keys 493817
sleep 8
[ -z "$(session)" ] && ok "the PIN logs nobody in" || bad "the PIN logged in"
shot login-after-the-pin
keys "correct horse"
until_says 40 yes there && ok "the password logs in" || bad "the password logs in"
sleep 15
lock && keys 493817 && unlocks "the PIN opens the lock screen after such a login"

step "what the system refused"
root 'journalctl --no-pager | grep -iE "avc: +denied" | grep -iE "pin|tpm" | sort -u | head -20' || true

root 'linux-pin-tpm-setup disable gnome'
root '! semodule -l 2>/dev/null | grep pin-tpm' && ok "no SELinux rule is left" || bad "an SELinux rule is left"
lock
shot after
keys 493817
stays "turned off: the PIN opens nothing"
keys "correct horse"
unlocks "turned off: the password"
