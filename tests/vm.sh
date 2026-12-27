#!/bin/bash
# Boots a real system with a simulated TPM and logs in there with a PIN: systemd, logind,
# SELinux and a restart, which containers cannot show. Nothing of this computer is changed.
#   tests/vm.sh CLOUD_IMAGE.qcow2 [gnome]
# With "gnome" it uses the lock screen of GNOME instead; SHOTS=FOLDER keeps pictures of it.
# Needs /dev/kvm, qemu, swtpm, cloud-localds and 6 GB of memory. Do not run it as root.
set -euo pipefail
image=$(readlink -f "$1")
cd "$(dirname "$(readlink -f "$0")")/.."
work=$(mktemp -d /tmp/pinguin-vm.XXXXXX)
finish() {
    [ ! -e "$work/qemu.pid" ] || kill "$(cat "$work/qemu.pid")" 2>/dev/null || true
    [ ! -e "$work/swtpm.pid" ] || kill "$(cat "$work/swtpm.pid")" 2>/dev/null || true
    rm -rf "$work"
}
trap finish EXIT
step() { echo "== $1"; }

ssh-keygen -q -t ed25519 -N '' -f "$work/key"
cat >"$work/user-data" <<TEXT
#cloud-config
disable_root: false
ssh_pwauth: false
users:
  - name: root
    ssh_authorized_keys: ["$(cat "$work/key.pub")"]
  - name: tester
    groups: [wheel, sudo]
    sudo: ALL=(ALL) ALL
    lock_passwd: false
    shell: /bin/bash
    plain_text_passwd: correct horse
    ssh_authorized_keys: ["$(cat "$work/key.pub")"]
TEXT
echo "instance-id: pinguin" >"$work/meta-data"
cloud-localds "$work/seed.img" "$work/user-data" "$work/meta-data"
qemu-img create -q -f qcow2 -F qcow2 -b "$image" "$work/disk.qcow2" 20G
mkdir "$work/tpm"

step "booting"
swtpm socket --tpm2 --tpmstate "dir=$work/tpm" --ctrl "type=unixio,path=$work/tpm.sock" \
    --pid "file=$work/swtpm.pid" --daemon
# The screen exists but nobody sees it: the test user needs a session at the machine.
qemu-system-x86_64 -enable-kvm -cpu host -smp "$(nproc)" -m 5G -display none -vga virtio -monitor "unix:$work/monitor,server=on,wait=off" \
    -drive "file=$work/disk.qcow2,if=virtio" -drive "file=$work/seed.img,if=virtio,format=raw" \
    -netdev user,id=net,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=net \
    -chardev "socket,id=tpm,path=$work/tpm.sock" -tpmdev emulator,id=tpm,chardev=tpm -device tpm-crb,tpmdev=tpm \
    -serial "file:$work/serial.log" -pidfile "$work/qemu.pid" -daemonize

options=(-i "$work/key" -p 2222 -o StrictHostKeyChecking=no -o "UserKnownHostsFile=/dev/null" -o LogLevel=ERROR
    -o ConnectTimeout=3 -o ServerAliveInterval=15 -o BatchMode=yes)
root() { ssh "${options[@]}" root@127.0.0.1 "$@"; }
answers() {
    for _ in $(seq 60); do
        ! root true 2>/dev/null || return 0
        sleep 2
    done
    echo "the system does not answer"; tail -30 "$work/serial.log"; exit 1
}
answers
root 'cloud-init status --wait >/dev/null || true; . /etc/os-release; echo "$PRETTY_NAME, SELinux: $(getenforce 2>/dev/null || echo none)"; ls -l /dev/tpm*'

step "building the package there"
git archive HEAD | root 'mkdir /home/tester/source && tar x -C /home/tester/source && chown -R tester: /home/tester/source'
root bash -s <<'TEXT'
set -euo pipefail
cd /home/tester/source
install=$(./setup.sh packages)
install=${install#sudo }
case $install in
    dnf*) add="dnf install -y -q" build=rpm extra="rpm-build polkit python3 audit tpm2-tools" ;;
    zypper*) add="zypper -qn install --allow-unsigned-rpm" build=rpm extra="rpm-build polkit python3 audit tpm2.0-tools pkexec sudo-policy-wheel-auth-self" ;;
    apt*) apt-get -q update; export DEBIAN_FRONTEND=noninteractive
        add="apt-get install -yq" build=deb extra="dpkg-dev polkitd pkexec python3 tpm2-tools" ;;
esac
{
    $add ${install#* install } $extra
    mkdir package && chown tester: package
    su tester -c "cd package && ../dist/$build/build.sh"
    $add ./package/pinguin[-_]*
} >/var/tmp/build.log 2>&1 || { tail -40 /var/tmp/build.log; exit 1; }
ls package
# The simulated chip allows 3 wrong PINs, of which the daemon uses 2. Real ones allow 32.
tpm2_dictionarylockout --setup-parameters --max-tries=32 --recovery-time=600 --lockout-recovery-time=600
# The test user is logged in at the screen, as someone at a desktop would be.
mkdir -p /etc/systemd/system/getty@tty1.service.d
cat >/etc/systemd/system/getty@tty1.service.d/login.conf <<'UNIT'
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin tester --noclear %I linux
UNIT
cat >>/home/tester/.bash_profile <<'PROFILE'
if [ "$(tty)" = /dev/tty1 ]; then
    python3 ~/source/tests/vm_inside.py >/var/tmp/result 2>&1; echo "exit $?" >>/var/tmp/result
    exec sleep infinity
fi
PROFILE
systemctl daemon-reload
TEXT

# part NAME: runs that part of vm_inside.py in the session at the screen.
part() {
    step "$1"
    root "rm -f /var/tmp/result; echo $1 >/var/tmp/part; chmod 644 /var/tmp/part; systemctl restart getty@tty1"
    for _ in $(seq 45); do
        ! root 'grep -q ^exit /var/tmp/result' 2>/dev/null || break
        sleep 2
    done
    root 'cat /var/tmp/result; tpm2_getcap properties-variable 2>/dev/null | grep -E "LOCKOUT_COUNTER|MAX_AUTH_FAIL"' || true
    root 'grep -q "^exit 0$" /var/tmp/result' || { echo "FAILED: $1"; failed=1; root "journalctl -b --no-pager -o short-monotonic | grep -iE 'pin-tpm|polkit|apparmor|avc' | tail -40; pkexec --version; systemctl cat polkit-agent-helper@.service polkit-agent-helper.socket" || true; }
}
failed=0
# As if the rule for the chip had come with the packages a moment ago.
root "chgrp root /dev/tpmrm0"
part setup
[ $failed = 0 ] || exit 1
if [ "${2:-}" = gnome ]; then
    system=$(root '. /etc/os-release; echo $ID')
    . tests/vm_gnome.sh
    [ $failed = 0 ] && echo "vm: all good"
    exit $failed
fi
part logins

step "over SSH the PIN is not asked for"
timeout 20 ssh "${options[@]}" -tt tester@127.0.0.1 'LC_ALL=C timeout --foreground 5 sudo id' </dev/null >"$work/remote" 2>&1 || true
tr -d '\r' <"$work/remote"; echo
grep -qi password "$work/remote" && ! grep -q PIN "$work/remote" || { echo "FAILED: SSH"; failed=1; }

step "restart"
before=$(root cat /proc/sys/kernel/random/boot_id)
root 'echo restart >/var/tmp/part; rm -f /var/tmp/result; systemctl reboot' || true
sleep 5
answers
[ "$(root cat /proc/sys/kernel/random/boot_id)" != "$before" ] || { echo "FAILED: it did not restart"; failed=1; }
root 'systemctl is-active linux-pin-tpmd' || failed=1
part restart

step "what the system refused"
root 'ps -eZ 2>/dev/null | grep pin-tpm; journalctl -b -1 --no-pager -o cat -u linux-pin-tpmd | tail -5; journalctl --no-pager | grep -iE "avc: +denied" | grep -iE "pin|tpm|polkit|sudo" | sort -u | head -20' || true
[ "$(root 'journalctl --no-pager | grep -iE "avc: +denied" | grep -ciE "pin.tpm|tpmrm|polkit-agent"' || true)" = 0 ] ||
    { echo "FAILED: SELinux refused something"; failed=1; }

part remove
[ $failed = 0 ] && echo "vm: all good"
exit $failed
