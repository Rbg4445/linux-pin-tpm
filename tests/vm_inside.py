#!/usr/bin/env python3
"""The part of tests/vm.sh that runs in the virtual machine, as a user who sits at the
screen. It answers the questions of the real programs on a terminal of its own.
It sets a PIN and changes login files, so never run it anywhere else."""

import os
import pty
import re
import select
import subprocess
import sys
import time

if os.path.realpath("/dev/fd/0") != "/dev/tty1" or not os.path.exists("/var/tmp/part"):
    sys.exit("only for the machine of tests/vm.sh")

PASSWORD, PIN = "correct horse", "493817"
ASK_PIN, ASK_PASSWORD = r"PIN \(or password\): ", r"[Pp]assword[^\n]*: "
failed = False


def run(command, *answers, seconds=20):
    """Runs the command; answers are (question, text) in order. Returns (code, output)."""
    pid, terminal = pty.fork()
    if pid == 0:
        os.environ.update(LC_ALL="C.UTF-8", PATH="/usr/sbin:/usr/bin:/sbin:/bin", TERM="dumb")
        os.execvp(command[0], command)
    output, new, answers, end = "", "", list(answers), time.time() + seconds
    while time.time() < end:
        if not select.select([terminal], [], [], 0.2)[0]:
            continue
        try:
            data = os.read(terminal, 4096).decode(errors="replace")
        except OSError:
            break
        output, new = output + data, new + data
        if answers and re.search(answers[0][0], new):
            time.sleep(0.2)  # until the program reads without showing it
            os.write(terminal, (answers.pop(0)[1] + "\n").encode())
            new = ""
    else:
        os.kill(pid, 9)
        output += "\n(took too long)"
    os.close(terminal)
    code = os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1])
    output = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", output)  # colours
    return (code if not answers else f"{code}, never asked {answers[0][0]!r}"), output


def check(name, good, output=""):
    global failed
    failed |= not good
    print("ok    " if good else "FAILED", name, flush=True)
    if not good:
        print("       | " + output.replace("\r", "").replace("\n", "\n       | "), flush=True)


def expect(name, command, *answers, code=0, says=r"", never=r"$^", seconds=20):
    got, output = run(command, *answers, seconds=seconds)
    check(name, got == code and re.search(says, output) and not re.search(never, output), f"{got}\n{output}")


def root(*command):
    """As root, with the password."""
    run(["sudo", "-k"])
    return run(["sudo", *command], (r"(PIN \(or password\)|[Pp]assword[^\n]*): ", PASSWORD), seconds=60)


SUDO = ["sudo", "sh", "-c", "echo I am $(id -un)"]
# As on a desktop, where a program of the user asks. The one inside pkexec runs as root.
PKEXEC = ["sh", "-c", "pkttyagent --process $$ & sleep 1; pkexec --disable-internal-agent id -un; code=$?; kill $!; exit $code"]
ROOT = r"(?m)^(I am )?root\r?$"


def forget():
    run(["sudo", "-k"])


def logins():
    forget()
    expect("sudo with the PIN", SUDO, (ASK_PIN, PIN), says=ROOT)
    forget()
    expect("sudo with the password at the PIN's question", SUDO, (ASK_PIN, PASSWORD), says=ROOT)
    forget()
    expect("a wrong PIN, then the password", SUDO, (ASK_PIN, "860251"), (ASK_PASSWORD, PASSWORD), says=ROOT)
    expect("administrator window (polkit) with the PIN", PKEXEC, (ASK_PIN, PIN), says=ROOT)
    expect("administrator window with the password", PKEXEC, (ASK_PIN, PASSWORD), says=ROOT)


part = open("/var/tmp/part").read().strip()
if part == "setup":
    forget()
    expect("sudo before: the password", SUDO, (ASK_PASSWORD, PASSWORD), says=ROOT, never="PIN")
    expect("polkit before: the password", PKEXEC, (ASK_PASSWORD, PASSWORD), says=ROOT, never="PIN")
    code, output = run(["pkexec", "id", "-un"], (ASK_PASSWORD, PASSWORD))
    print("note   pkexec with its own question, before:", code, " / ".join(output.split("\r\n")), flush=True)
    forget()
    expect(
        "install, and a first PIN",
        ["linux-pin-tpm-setup", "install"],
        (ASK_PASSWORD, PASSWORD),
        ("New PIN: ", PIN),
        ("Repeat new PIN: ", PIN),
        says="daemon installed and running",
        seconds=60,
    )
    for place in "sudo", "admin":
        code, output = root("linux-pin-tpm-setup", "enable", place)
        check(f"enable {place}", code == 0, output)
elif part == "logins":
    logins()
    code, output = root("systemctl", "stop", "linux-pin-tpmd")
    check("stop the daemon", code == 0, output)
    forget()
    expect("no daemon: the password works", SUDO, (ASK_PASSWORD, PASSWORD), says=ROOT)
    code, output = root("systemctl", "start", "linux-pin-tpmd")
    check("start the daemon", code == 0, output)
elif part == "restart":
    logins()
    code, output = run(["pkexec", "id", "-un"], (r"(PIN|Password).*: ", PASSWORD))
    print("note   pkexec with its own question:", code, " / ".join(output.split("\r\n")), flush=True)
elif part == "remove":
    remove = "dnf remove -y -q pinguin" if os.path.exists("/usr/bin/dnf") else \
        "zypper -qn remove pinguin" if os.path.exists("/usr/bin/zypper") else "apt-get purge -yq pinguin"
    code, output = root(*remove.split())
    check("remove the package", code == 0, output)
    forget()
    expect("sudo after: the password", SUDO, (ASK_PASSWORD, PASSWORD), says=ROOT, never="PIN")
    expect("polkit after: the password", PKEXEC, (ASK_PASSWORD, PASSWORD), says=ROOT, never="PIN")
    left = subprocess.run("grep -rl linux_pin_tpm /etc/pam.d /usr/lib/pam.d", shell=True, capture_output=True, text=True)
    check("no login file names it", left.returncode == 1, left.stdout + left.stderr)
else:
    sys.exit(f"unknown part {part}")
sys.exit(failed)
