#!/usr/bin/env python3
"""Logs in through libpam, the PAM module, the daemon and a simulated TPM, the way
sudo, a lock screen and polkit do. Run as root, after: cargo build --workspace

Everything happens in namespaces of its own: the user, the login files and logind's
records below are made up, and nobody outside can reach the simulated TPM."""

import ctypes
import fcntl
import os
import shutil
import signal
import socket
import struct
import subprocess
import sys
import time
from ctypes import CFUNCTYPE, POINTER, Structure, byref, c_char_p, c_int, c_void_p

if os.geteuid() != 0:
    sys.exit("run this as root")
ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
if sys.argv[1:] != ["inside"]:
    apart = "unshare --mount --propagation private --net --pid --fork --kill-child --mount-proc --".split()
    os.execvp(apart[0], [*apart, sys.executable, os.path.realpath(__file__), "inside"])
if os.getpid() != 1:
    sys.exit('run it without "inside"')

NAME, UID, PIN, PASSWORD = "pin-test-user", 54321, "493817", "correct horse"
PORT = 2321
T = "/run/test"
SOCKET = f"{T}/socket"
ENV = {"PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "LC_ALL": "C.UTF-8", "TSS2_LOG": "all+none"}
os.environ.clear()
os.environ.update(ENV)


def write(path, text, mode=0o644):
    with open(path, "w") as file:
        file.write(text)
    os.chmod(path, mode)


def mount(*args):
    subprocess.run(["mount", *args], check=True)


# The made-up computer.
mount("-t", "tmpfs", "-o", "mode=755", "none", "/run")
mount("-t", "tmpfs", "-o", "mode=755", "none", "/etc/pam.d")
# Ubuntu's AppArmor lets swtpm write there, but not in /run.
mount("-t", "tmpfs", "-o", "mode=1777", "none", "/tmp")
for folder in (T, "/tmp/tpm", "/run/systemd/users", "/run/systemd/sessions", "/run/systemd/seats"):
    os.makedirs(folder)
for library in ("libcrypt.so.1", "libcrypt.so.2"):
    try:
        crypt = ctypes.CDLL(library).crypt
        break
    except OSError:
        pass
crypt.restype = c_char_p
HASH = crypt(PASSWORD.encode(), b"$6$pinguin").decode()
real = {path: open(path).read() for path in ("/etc/passwd", "/etc/shadow")}
for path in real:
    copy = f"{T}/{os.path.basename(path)}"
    shutil.copy2(path, copy)
    os.chown(copy, os.stat(path).st_uid, os.stat(path).st_gid)
    mount("--bind", copy, path)


def account(password_hash):
    """Within the same files, since they are mounted one by one."""
    for path, line in (
        ("/etc/passwd", f"{NAME}:x:{UID}:{UID}::/:/bin/sh\n"),
        ("/etc/shadow", f"{NAME}:{password_hash}:20000::::::\n"),
    ):
        with open(path, "w") as file:
            file.write(real[path].rstrip("\n") + "\n" + line)


# If someone starts this over SSH, their session must not count.
own = [part[8:-6] for part in open("/proc/self/cgroup").read().strip().split("/")
       if part.startswith("session-") and part.endswith(".scope")]


def session(remote=0, seat="seat0", active=True):
    write(f"/run/systemd/users/{UID}", f"NAME={NAME}\nSTATE=active\nSESSIONS=t1\n"
          + ("ACTIVE_SESSIONS=t1\n" if active else ""))
    text = f"UID={UID}\nUSER={NAME}\nACTIVE=1\nSTATE=active\nREMOTE={remote}\n"
    write("/run/systemd/sessions/t1", text + (f"SEAT={seat}\n" if seat else ""))
    for name in own:
        write(f"/run/systemd/sessions/{name}", "UID=0\nACTIVE=1\nSTATE=active\nREMOTE=0\n")


shutil.copy(f"{ROOT}/target/debug/libpam_linux_pin_tpm.so", f"{T}/module.so")
# Like "setup.sh enable": our line, then the password.
for name in ("pin-test", "polkit-1", "gdm-password", "kde"):
    write(f"/etc/pam.d/{name}", f"-auth sufficient {T}/module.so socket={SOCKET}\n"
          "auth required pam_unix.so try_first_pass\naccount required pam_permit.so\n")

# The loopback device of the new network.
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
    fcntl.ioctl(s, 0x8914, struct.pack("16sh14x", b"lo", 1))  # SIOCSIFFLAGS, IFF_UP


def start(*command):
    return subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=open(f"{T}/log", "a"))


def wait_for(what, done):
    for _ in range(200):
        if done():
            return
        time.sleep(0.05)
    sys.exit(f"{what} did not start: {open(f'{T}/log').read()}")


def listens():
    # Port 2321 in state 0A; connecting would use up the only place.
    return all(any(line.split()[1].endswith(f":{port:04X}") and line.split()[3] == "0A"
                   for line in open("/proc/net/tcp").readlines()[1:]) for port in (PORT, PORT + 1))


def daemon():
    process = start(f"{ROOT}/target/debug/linux-pin-tpmd", "--insecure-swtpm", str(PORT),
                    "--socket", SOCKET, "--state", f"{T}/state")
    wait_for("the daemon", lambda: os.path.exists(SOCKET))
    return process


def control(*args, answer=""):
    return subprocess.run([f"{ROOT}/target/debug/linux-pin-tpm", *args, "--uid", str(UID),
                           "--socket", SOCKET], input=answer, text=True, capture_output=True)


# What libpam expects of a program that logs someone in.
class Message(Structure):
    _fields_ = [("style", c_int), ("text", c_char_p)]


class Response(Structure):
    _fields_ = [("text", c_void_p), ("code", c_int)]


TALK = CFUNCTYPE(c_int, c_int, POINTER(POINTER(Message)), POINTER(POINTER(Response)), c_void_p)


class Conversation(Structure):
    _fields_ = [("talk", TALK), ("data", c_void_p)]


pam = ctypes.CDLL("libpam.so.0")
libc = ctypes.CDLL("libc.so.6")
libc.calloc.restype = libc.strdup.restype = c_void_p
libc.calloc.argtypes = [ctypes.c_size_t, ctypes.c_size_t]
pam.pam_start.argtypes = [c_char_p, c_char_p, POINTER(Conversation), POINTER(c_void_p)]
pam.pam_set_item.argtypes = [c_void_p, c_int, c_char_p]
pam.pam_putenv.argtypes = [c_void_p, c_char_p]
for function in (pam.pam_authenticate, pam.pam_setcred, pam.pam_end):
    function.argtypes = [c_void_p, c_int]
PAM_RHOST, PAM_RUSER, PAM_ESTABLISH_CRED = 4, 8, 2


def log_in(service, answers, ruser, rhost, seat):
    """Returns whether it worked, and everything that was asked and said."""
    seen, left = [], list(answers)

    def talk(count, messages, responses, _):
        array = libc.calloc(count, ctypes.sizeof(Response))
        out = ctypes.cast(array, POINTER(Response))
        for i in range(count):
            seen.append(messages[i].contents.text.decode())
            if messages[i].contents.style in (1, 2):  # a question
                if not left:
                    seen.append("no answer left")
                    return 19  # PAM_CONV_ERR
                out[i].text = libc.strdup(left.pop(0).encode())
        responses[0] = out
        return 0

    conversation = Conversation(TALK(talk), None)
    handle = c_void_p()
    assert pam.pam_start(service.encode(), NAME.encode(), byref(conversation), byref(handle)) == 0
    if ruser:
        pam.pam_set_item(handle, PAM_RUSER, ruser.encode())
    if rhost:
        pam.pam_set_item(handle, PAM_RHOST, rhost.encode())
    if seat:
        pam.pam_putenv(handle, f"XDG_SEAT={seat}".encode())
    result = pam.pam_authenticate(handle, 0)
    if result == 0:
        result = pam.pam_setcred(handle, PAM_ESTABLISH_CRED)
    pam.pam_end(handle, result)
    return result == 0, seen, len(left)


failed = False


def check(what, answers, works, says=(), never=(), ruser=NAME, rhost=None, as_user=False,
          service="pin-test", connected=None, seat=None):
    """In a process of its own, as sudo (root, who says for whom) or as a lock screen, or
    like polkit's helper, to which the user with the number `connected` is connected,
    or like GDM, which asks for the screen `seat`."""
    global failed
    read, out = os.pipe()
    child = os.fork()
    if child == 0:
        if as_user:
            os.setgroups([])
            os.setgid(UID)
            os.setuid(UID)
            ruser = None
        if connected is not None:
            # The kernel notes who made the pair.
            os.seteuid(connected)
            pair = socket.socketpair()
            os.seteuid(0)
            os.dup2(pair[0].fileno(), 0)
        os.write(out, repr(log_in(service, answers, ruser, rhost, seat)).encode())
        os._exit(0)
    os.close(out)
    with os.fdopen(read) as pipe:
        text = pipe.read()
    os.waitpid(child, 0)
    worked, seen, left = eval(text) if text else (None, ["it crashed"], 0)
    words = "\n".join(seen)
    good = (worked == works and left == 0 and "no answer left" not in seen
            and all(w in words for w in says) and not any(w in words for w in never))
    print("ok    " if good else "FAILED", what, "" if good else f"-> {worked}, {left} left, {seen}")
    failed |= not good


OFFER = "PIN (or password)"
account(HASH)
session()
start("swtpm", "socket", "--tpm2", "--flags", "not-need-init,startup-clear", "--tpmstate", "dir=/tmp/tpm",
      "--server", f"type=tcp,port={PORT},bindaddr=127.0.0.1",
      "--ctrl", f"type=tcp,port={PORT + 1},bindaddr=127.0.0.1")
wait_for("swtpm", listens)
subprocess.run(["tpm2_dictionarylockout", "-T", f"swtpm:host=127.0.0.1,port={PORT}", "--setup-parameters",
                "--max-tries=32", "--recovery-time=1000", "--lockout-recovery-time=1000"], check=True)
running = daemon()

check("no PIN set: only the password is asked for", [PASSWORD], True, never=[OFFER])
done = control("set-pin", "--stdin", answer=f"{PIN}\n")
if done.returncode:
    sys.exit(f"no PIN set: {done.stdout}{done.stderr}")

check("the right PIN is enough", [PIN], True, says=[OFFER])
check("the right PIN on a lock screen, which runs as the user", [PIN], True, says=[OFFER], as_user=True)
check("a wrong PIN and a wrong password", ["111222", "wrong"], False, says=["Wrong PIN."])
check("a wrong PIN, then the password", ["111222", PASSWORD], True, says=["Wrong PIN."])
check("the PIN is no password", ["", PIN], False, says=[OFFER])
check("an empty PIN, then the password", ["", PASSWORD], True, says=[OFFER])
check("the password instead of the PIN is not asked for twice", [PASSWORD], True, says=[OFFER])
check("the next right PIN tells of the wrong ones", [PIN], True, says=["Wrong PINs were tried"])
check("another user asks", [PIN], False, never=[OFFER], ruser="bob")
check("nobody says who asks", [PIN], False, never=[OFFER], ruser=None)
check("from another computer", [PIN], False, never=[OFFER], rhost="192.0.2.1")
check("polkit, asked by the user", [PIN], True, says=[OFFER], service="polkit-1", connected=UID)
check("polkit, asked by another user", [PIN], False, never=[OFFER], service="polkit-1", connected=UID + 1)
check("polkit, asked by nobody known", [PIN], False, never=[OFFER], service="polkit-1")
GDM = {"service": "gdm-password", "ruser": None}
check("GNOME's lock screen", [PIN], True, says=[OFFER], seat="seat0", **GDM)
check("GNOME's lock screen, with the password", [PASSWORD], True, says=[OFFER], seat="seat0", **GDM)
check("GDM at another screen", [PIN], False, never=[OFFER], seat="seat1", **GDM)
check("GDM without a screen", [PIN], False, never=[OFFER], **GDM)
check("GDM for another computer", [PIN], False, never=[OFFER], seat="seat0", rhost="0.0.0.0", **GDM)
session(active=False)
check("GDM's login screen", [PIN], False, never=[OFFER], seat="seat0", **GDM)
check("GDM's login screen, with the password", [PASSWORD], True, never=[OFFER], seat="seat0", **GDM)
session(remote=1)
check("GDM, but the session is remote", [PIN], False, never=[OFFER], seat="seat0", **GDM)
check("a remote session", [PIN], False, never=[OFFER])
session(seat=None)
check("a session without a screen", [PIN], False, never=[OFFER])
session(active=False)
check("someone else has the screen", [PIN], False, never=[OFFER])
check("the password works there", [PASSWORD], True, never=[OFFER])
session()
account("!" + HASH)
check("a locked account", [PIN], False, never=[OFFER])
account(HASH)

running.send_signal(signal.SIGTERM)
running.wait()
check("the daemon is gone: the password works", [PASSWORD], True, never=[OFFER])
check("the daemon is gone: the PIN does not", [PIN], False, never=[OFFER])
if os.path.exists(SOCKET):
    os.unlink(SOCKET)
daemon()

for left in ("", "", "2 attempts left", "1 attempt left", "It is now blocked"):
    check("a wrong PIN again", ["111222", "wrong"], False, says=["Wrong PIN", left])
check("blocked: the right PIN does not help", [PIN], False, says=["PIN is blocked"], never=[OFFER])
check("blocked: the password works", [PASSWORD], True, says=["PIN is blocked"], never=[OFFER])
control("reset")
check("root ended the block", [PIN], True, says=[OFFER])

# A second PIN for becoming administrator. Whatever is not a lock screen wants it.
ADMIN, ADMIN_OFFER = "716093", "Administrator PIN (or password)"
done = control("set-pin", "--admin", "--stdin", answer=f"{PIN}\n{PIN}\n")
if done.returncode != 3 or "must differ" not in done.stderr:
    sys.exit(f"the same PIN twice: {done}")
done = control("set-pin", "--admin", "--stdin", answer=f"{PIN}\n{ADMIN}\n")
if done.returncode:
    sys.exit(f"no administrator PIN set: {done.stdout}{done.stderr}")
check("the administrator PIN for sudo", [ADMIN], True, says=[ADMIN_OFFER])
check("the normal PIN is not enough there", [PIN, "wrong"], False, says=[ADMIN_OFFER, "Wrong PIN."])
check("the password still is", [PASSWORD], True, says=[ADMIN_OFFER])
check("polkit wants the administrator PIN", [PIN, "wrong"], False, says=[ADMIN_OFFER], service="polkit-1", connected=UID)
check("polkit takes the administrator PIN", [ADMIN], True, says=[ADMIN_OFFER], service="polkit-1", connected=UID)
check("GNOME's lock screen wants the normal one", [PIN], True, says=[OFFER], never=[ADMIN_OFFER], seat="seat0", **GDM)
check("KDE's lock screen wants the normal one", [PIN], True, says=[OFFER], never=[ADMIN_OFFER], service="kde", as_user=True)
check("KDE's lock screen refuses the other", [ADMIN, "wrong"], False, service="kde", as_user=True)
for _ in range(5):
    check("a wrong administrator PIN", ["111222", "wrong"], False, says=["Wrong PIN"])
check("blocked: the normal PIN does not stand in", [PIN], False, says=["PIN is blocked"], never=[OFFER])
check("the lock screen is not blocked with it", [PIN], True, says=[OFFER], service="kde", as_user=True)
control("remove", "--admin")
check("without it the normal PIN counts again", [PIN], True, says=[OFFER], never=[ADMIN_OFFER])

write(f"{T}/module.so", "broken")
check("a broken module: the password works", [PASSWORD], True, never=[OFFER])
os.unlink(f"{T}/module.so")
check("a missing module: the password works", [PASSWORD], True, never=[OFFER])

print("pam: FAILED" if failed else "pam: all good")
sys.exit(failed)
