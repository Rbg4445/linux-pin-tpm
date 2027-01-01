# PinGuin

![PinGuin: Sign in to Linux with a PIN that your TPM chip checks](docs/en/hero.svg)

[Türkçe](README.tr.md)

[![Tests](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml)
[![last commit](https://img.shields.io/github/last-commit/Rbg4445/linux-pin-tpm?label=last%20commit&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/commits/main)
[![stars](https://img.shields.io/github/stars/Rbg4445/linux-pin-tpm?style=flat&label=stars&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/stargazers)
[![open issues](https://img.shields.io/github/issues/Rbg4445/linux-pin-tpm?label=open%20issues&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/issues)

PIN + penguin: sign in with a PIN on Linux, like Windows Hello: the TPM 2.0 chip in your
computer checks the PIN, and your password stays as the fallback. The commands and
files are still called `linux-pin-tpm`, the first name of this project.

| | |
|---|---|
| ![Bound to this chip. The PIN is worthless on any other computer. Copying the disk does not take it along.](docs/en/card-chip.svg) | ![The password stays. Leave the PIN empty, or type the password right there. You never depend on the PIN.](docs/en/card-password.svg) |
| ![Five tries. Then the PIN is blocked for 5 minutes, longer each time. A restart does not help.](docs/en/card-block.svg) | ![Only for you, only here. No other account can try your PIN, and SSH logins to your computer never ask for it.](docs/en/card-here.svg) |
| ![Never written down. The PIN is stretched with Argon2id and used only once. No file contains it.](docs/en/card-stored.svg) | ![A switch for each place. Turn it on for the lock screen, sudo, administrator windows or websites, and off again.](docs/en/card-switch.svg) |
| ![English and Turkish. Windows, messages and setup follow the language of your system.](docs/en/card-language.svg) | ![Open to inspect. Written in Rust. The tests log in for real, against a simulated chip, after every change.](docs/en/card-open.svg) |

All 52 pictures: [gallery](docs/gallery.md)

> [!WARNING]
> **Experimental. Keep your password login.** So far it has run on a real
> TPM chip in [one computer of ours, and one user reports a second](#tried-on-a-real-chip). Its PIN box for the KDE lock
> screen has only been tried with Plasma 6.8.4, and GNOME's lock screen only in virtual machines. No independent expert has reviewed
> the code, which was written with the help of Claude, an AI.
>
> **Use it at your own risk.** It comes without any warranty, and the authors are
> not liable for any damage, such as lost data, being locked out or a break-in, as
> far as the law allows. See the [license](#license).

![Wanted: other computers. Two have been tried so far. Yours could be the third.](docs/en/section-join.svg)

**Wanted: people to test it on real hardware and to review the code.** See
[CONTRIBUTING.md](CONTRIBUTING.md). Tried it already? [Tell us how it went](https://github.com/Rbg4445/linux-pin-tpm/issues/new?template=tried-it.yml), good or bad.

## On the lock screen

![Back to work with a few digits. The PIN box sits in Plasma's own lock screen.](docs/en/section-lock.svg)

![The PIN box in Plasma's lock screen](docs/en/lock-screen.webp)

| Typing the PIN | A wrong PIN | Blocked: the password is asked for |
|---|---|---|
| ![Typing the PIN](docs/en/lock-typing.webp) | ![A wrong PIN](docs/en/lock-wrong.webp) | ![Blocked: the password is asked for](docs/en/lock-blocked.webp) |

<sub>Plasma's own lock screen drawn in memory with a pretend user.</sub>

**GNOME (new):** `./setup.sh enable gnome` lets GNOME's own lock screen ask for the PIN. The
password also works there. The PIN only opens a session that is already yours and on that
screen; logging in after a start or as another user still takes the password.

![GNOME's lock screen asks for the PIN or the password](docs/en/gnome-lock.webp)

<sub>GNOME 50 in Ubuntu 26.04, in a virtual machine with a simulated TPM. Nobody has reported it from a real computer yet.</sub>

## How it works

![The chip decides. A right PIN is a signature from the TPM, not a match with a file.](docs/en/section-how.svg)

![Lock screen, sudo: you type the PIN → PAM module: checks who is asking and from where → PIN daemon: counts the attempts and asks the chip → TPM chip: signs only with the right PIN](docs/en/how-it-works.svg)

- The PIN is never written to disk, and the TPM never gets it as typed: Argon2id
  stretches it first. With the right PIN the TPM signs random data, and the
  daemon checks the signature itself.
- Easy PINs such as `123456` are refused.
- Users can only try their own PIN. `root` sets the first one; changing it takes
  the old PIN.
- 5 wrong PINs in a row block the user for 5 minutes. Each further block lasts
  twice as long, and before it ends only `root` can lift it.
- If the right PIN does not follow a wrong one within a minute, a message appears on
  the desktop.
- The TPM's own attempt counter is shared with LUKS and BitLocker PINs, so the
  daemon never uses the last quarter of its attempts.
- The PAM module only offers the PIN to users with an open session at the machine.
  SSH, `su` and the first login ask for the password.
- You can type the password instead of the PIN, or leave it empty to go on to the
  password.
- Clients give up after 5 seconds without an answer. A daemon that hangs stops
  itself, and systemd starts it again.

![A wrong PIN: It is counted before the chip is even asked.; One minute later: No right PIN since? A message appears on your desktop.; Five in a row: The PIN is blocked everywhere at once: screen, sudo, sites.; Meanwhile: Your password works, as it always does.](docs/en/wrong-pin.svg)

![How long does a block last? Each one lasts twice as long as the one before, up to 24 hours. The right PIN starts over.](docs/en/block-times.svg)

![The last attempts are never used. The chip counts wrong PINs for disk encryption too. Example: a chip that allows 32.](docs/en/attempts-kept.svg)

## Installation

![One command to install, one to remove. Your password works before, during and after.](docs/en/section-install.svg)

![KDE lock screen: on / unchanged; sudo: if you turn it on / unchanged; Administrator windows: if you turn it on / unchanged; Passkeys, SSH, Git: if you turn it on / on; Your password: keeps working / keeps working](docs/en/install-modes.svg)

**Ready packages** for Debian 13, Ubuntu 26.04, Fedora and openSUSE are on the
[release page](https://github.com/Rbg4445/linux-pin-tpm/releases/latest), with the commands
that install them. You need a TPM 2.0. The package turns nothing on by itself:

    linux-pin-tpm-setup install         # your PIN, and the KDE lock screen
    linux-pin-tpm-setup enable gnome    # GNOME instead of KDE: its lock screen

**From source**, on any distribution with systemd and Rust 1.85: download the repository,
then run in it:

    ./setup.sh packages      # prints the command that installs what your distribution needs
    ./setup.sh install       # builds, installs, helps you set a PIN, turns it on for the KDE lock screen
    ./setup.sh enable sudo   # for sudo too, if you like
    ./setup.sh enable gnome  # GNOME instead of KDE: its lock screen
    ./setup.sh enable admin  # and for the desktop's administrator windows (polkit)
    ./setup.sh status
    ./setup.sh check         # looks for what weakens the PIN, such as an unencrypted disk
    ./setup.sh report        # what to paste into a bug report
    ./setup.sh uninstall     # undoes everything

With Qt 6 and its development files, `install` ends with a short guide that asks for
your first PIN. Without them the terminal asks.

"PinGuin" in the application menu has the settings: change or delete the PIN, a second
PIN only for `sudo` and administrator windows, a switch
for each place that asks for it, the list of your passkeys, the security check,
and colours, language, size and messages. It also tells you when a new version is out.

| The guide after installing | A switch for each place where the PIN works |
|---|---|
| ![The guide after installing](docs/en/window-guide.webp) | ![A switch for each place where the PIN works](docs/en/window-settings.webp) |

| Your passkeys, each with a button to delete it | What weakens the PIN on this computer |
|---|---|
| ![Your passkeys, each with a button to delete it](docs/en/window-passkeys.webp) | ![What weakens the PIN on this computer](docs/en/window-check.webp) |

<details>
<summary><b>More windows: first PIN, mistakes, dark desktop</b></summary>

| Choosing the first PIN | The guide for websites only |
|---|---|
| ![Choosing the first PIN](docs/en/window-first.webp) | ![The guide for websites only](docs/en/window-sites.webp) |

| Changing the PIN: the current one was wrong | A PIN that is too easy is refused |
|---|---|
| ![Changing the PIN: the current one was wrong](docs/en/window-wrong.webp) | ![A PIN that is too easy is refused](docs/en/window-weak.webp) |

| The PIN is blocked for now | Deleting a PIN, also a forgotten one |
|---|---|
| ![The PIN is blocked for now](docs/en/window-blocked.webp) | ![Deleting a PIN, also a forgotten one](docs/en/window-forgot.webp) |

| Settings on a dark desktop | The guide on a dark desktop |
|---|---|
| ![Settings on a dark desktop](docs/en/dark-settings.webp) | ![The guide on a dark desktop](docs/en/dark-guide.webp) |

| Colours, language, size and messages |
|---|
| ![Colours, language, size and messages](docs/en/window-look.webp) |

</details>

Run `install` again to update. The PIN box appears after you next log in. The
login screen, SSH and `system-auth` are left alone, and the password keeps
working everywhere.

**Only for websites.** `./setup.sh install passkey` sets up [passkeys](#passkeys-first-version)
and nothing else. The PAM module is not even installed (the packages below bring it, but turned off), so logging in to the
computer, `sudo` and the lock screen stay exactly as they are. This also needs Qt 6
and a C++ compiler. To update later, run the same command.

### Distributions

One code base for all of them, no forks, so that every security fix reaches everyone.

| | Package | Tried automatically on |
|---|---|---|
| Arch, CachyOS, EndeavourOS, Manjaro | [dist/arch](dist/arch) | Arch, CachyOS |
| Debian, Ubuntu, Mint, KDE neon | [dist/deb](dist/deb) | Debian 13, Ubuntu 26.04 |
| Fedora, Nobara | [dist/rpm](dist/rpm) | Fedora |
| openSUSE | [dist/rpm](dist/rpm) | Tumbleweed, Leap 16.0 |

[Tried automatically](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/distributions.yml) means: in a
container it builds, passes the tests, logs in through libpam with a simulated TPM, and the
package installs and leaves again without changing a login file. The others in the table use the same packages but have not been tried.

![Five real systems, started and restarted. checks passed in 5 virtual machines: 110 / 110; distributions passed in containers: 7 / 7; real computers tried so far: 2](docs/en/tried-systems.svg)

[Five of them](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/vm.yml) are also started as whole virtual machines, with SELinux on where the
system turns it on (Fedora, openSUSE). There the package is installed, `sudo` and administrator
prompts are answered with the PIN, a wrong PIN and the password, the daemon is stopped, the
machine is restarted and the package removed. Fedora, Ubuntu and Debian do it once more with
GNOME: a program types the PIN, a wrong PIN and the password on its lock screen and its login
screen. None of this covers a real chip, or KDE's lock screen.

- **The lock screen** takes the PIN on KDE Plasma and GNOME. On other desktops, `sudo`,
  administrator windows and passkeys can use it.
- **openSUSE** may let `sudo` ask for root's password instead of yours, and then it never
  asks for your PIN. Its package `sudo-policy-wheel-auth-self` changes that for members of
  the group `wheel`; the virtual machines have it installed.
- **Older systems** such as Ubuntu 24.04 and Mint 22 have a Rust that is too old; get it
  from [rustup.rs](https://rustup.rs).
- **Not supported:** systems without systemd (Void, Alpine, Artix), and those with a
  read-only `/usr` (Fedora Atomic, Bazzite, SteamOS) or without `/usr/lib` (NixOS).

**Arch package** `pinguin`. Not in the AUR, which takes no new accounts at the
moment. Build it from [dist/arch](dist/arch) instead, after `./setup.sh uninstall`
if you used that before:

    cd dist/arch && makepkg -si

It installs `linux-pin-tpm-setup`, which takes the same
commands as `setup.sh`. Nothing is on until you run `linux-pin-tpm-setup install`,
and removing the package first turns the PIN off everywhere.

**Debian package** `pinguin`, for Debian 13 and newer. `dist/deb/build.sh` builds it
and names what it needs for that. If you used `./setup.sh install` before, run
`./setup.sh uninstall` first. Then:

    sudo apt install ./pinguin_*.deb
    linux-pin-tpm-setup install

The PIN box for the lock screen has only been tried with Plasma 6.8.4, and Debian 13
has an older Plasma.

**Package for Fedora and openSUSE** `pinguin`. Install what `./setup.sh packages` prints,
and `rpm-build`. If you used `./setup.sh install` before, run `./setup.sh uninstall`
first. Then:

    dist/rpm/build.sh
    sudo dnf install ./pinguin-*.rpm                              # Fedora
    sudo zypper install --allow-unsigned-rpm ./pinguin-*.rpm      # openSUSE
    linux-pin-tpm-setup install

## Trying it without a TPM

![Tested without touching your system. Every test brings a simulated TPM of its own.](docs/en/section-tests.svg)

Debian: `swtpm tpm2-tools libtss2-dev cargo gcc pkg-config`

    cargo test --workspace   # each test starts its own swtpm; do not run as root
    cargo build --workspace && sudo tests/pam.py   # logins through libpam, apart from the real system

By hand:

    mkdir -p /tmp/tpm
    swtpm socket --tpm2 --flags not-need-init,startup-clear \
      --tpmstate dir=/tmp/tpm \
      --server type=tcp,port=2321,bindaddr=127.0.0.1 \
      --ctrl type=tcp,port=2322,bindaddr=127.0.0.1 &
    cargo build
    export TSS2_LOG=all+none
    target/debug/linux-pin-tpmd --insecure-swtpm 2321 --socket /tmp/lpt.sock --state /tmp/lpt &
    sudo target/debug/linux-pin-tpm set-pin --uid $(id -u) --socket /tmp/lpt.sock
    target/debug/linux-pin-tpm verify --socket /tmp/lpt.sock
    target/debug/linux-pin-tpm status --socket /tmp/lpt.sock

`kde/test/run.sh` tests the PIN box with a pretend login and opens no window.

## Known limits

- `root` can change or remove any PIN and lift any block.
- A password of 6 to 12 digits is taken for a PIN; leave the PIN empty first.
- `swtpm` allows only 3 attempts by default, so the daemon stops after 2.
- Only KDE Plasma has a PIN box of its own; GNOME asks in its password field. The box adds to Plasma's lock screen
  without copying or changing KDE's files; if the box breaks, Plasma's normal
  lock screen stays.

## Security

![What it stops, and what it does not. We would rather tell you than have you find out.](docs/en/section-security.svg)

![Stops: Guessing: blocked after 5 wrong PINs; Reading the PIN from a disk without its computer; Another account trying your PIN; Using your passkeys on another computer. Does not stop: Malware in your own account; A stolen computer whose disk is not encrypted; Whoever is root already; Someone who watches you type](docs/en/protects.svg)

The whole list, with reasons: [SECURITY.md](SECURITY.md).

## Tried on a real chip

26-27 December 2026, a desktop computer with a 12th generation Intel processor,
CachyOS, Plasma 6.8.4:

| Test | Result |
|---|---|
| Setting a PIN, the right PIN, restarting the daemon | ✅ |
| A wrong PIN is refused, and the chip's own counter goes from 0 to 1 | ✅ |
| `sudo`: with the PIN, with the password after an empty PIN, with the password while the daemon is stopped | ✅ |
| Creating a passkey on webauthn.io | ✅ |
| Unlocking the Plasma lock screen with the PIN, typed into Plasma's own password field | ✅ |
| The PIN box on the lock screen: wrong PIN, then the right one | ✅ |
| KDE's administrator window: with the PIN, with the password | ✅ |
| The PIN after a reboot | ✅ |
| The message on the desktop after a wrong PIN | ✅ |
| The block after 5 wrong PINs, uninstalling, the guide and the settings window | Not yet tried on this chip |

**Reported by a user:** [glzd](https://github.com/Rbg4445/linux-pin-tpm/issues/4) ran it on an ASUS ProArt P16 (RTX Spark N1X) with
Ubuntu 26.04 next to Windows 11, and writes that it worked perfectly, also alongside
Windows Hello. That was a version from before 0.7.0, later with changes of their own. Its
TPM is a Nuvoton NPCT75x with firmware 7.2.4.1. We have not checked it ourselves.

Two computers do not show that it works on other chips.

## Passkeys (first version)

![Websites without passwords. The key lives in the chip, and only your PIN wakes it.](docs/en/section-passkeys.svg)

`./setup.sh enable passkey` shows browsers a security key that lives in the TPM.
A window asks for your PIN, and the TPM itself refuses to sign without it. This
also needs a C++ compiler and Qt 6. It was tried with Chromium and Firefox
on a demo site in the virtual test setup, and a passkey was created on
webauthn.io with a real chip.

![Website: asks for a passkey → Browser: sees an ordinary security key → PIN window: shows the website's name, asks for the PIN → TPM chip: signs only with the right PIN](docs/en/passkey-flow.svg)

| Creating a passkey | Signing in |
|---|---|
| ![Creating a passkey](docs/en/passkey-create.webp) | ![Signing in](docs/en/passkey-sign-in.webp) |

<details>
<summary><b>More: wrong PIN, several accounts, dark desktop</b></summary>

| The passkey is saved | A wrong PIN, and the attempts left |
|---|---|
| ![The passkey is saved](docs/en/passkey-saved.webp) | ![A wrong PIN, and the attempts left](docs/en/passkey-wrong.webp) |

| Several accounts | A passkey of an earlier PIN |
|---|---|
| ![Several accounts](docs/en/passkey-choose.webp) | ![A passkey of an earlier PIN](docs/en/passkey-stale.webp) |

| Signing in on a dark desktop | SSH on a dark desktop |
|---|---|
| ![Signing in on a dark desktop](docs/en/dark-passkey.webp) | ![SSH on a dark desktop](docs/en/dark-ssh.webp) |

</details>

### SSH and Git

![The same key for servers and commits. OpenSSH and Git use it like a hardware security key.](docs/en/section-ssh.svg)

![ssh, git commit -S: wants a signature → OpenSSH: finds the key as ecdsa-sk → PIN window: opens for every login and every signature → TPM chip: signs only with the right PIN](docs/en/ssh-flow.svg)

| Creating an SSH key | Allowing a login or a signature |
|---|---|
| ![Creating an SSH key](docs/en/ssh-create.webp) | ![Allowing a login or a signature](docs/en/ssh-use.webp) |

The same security key works with OpenSSH, which knows such keys as `ecdsa-sk`. Each
login, and each signature, asks for the PIN in the window:

    ssh-keygen -t ecdsa-sk -f ~/.ssh/id_pinguin
    ssh-copy-id -i ~/.ssh/id_pinguin.pub you@server

To sign Git commits with it:

    git config --global gpg.format ssh
    git config --global user.signingkey ~/.ssh/id_pinguin.pub
    git commit -S

The file `~/.ssh/id_pinguin` is useless without this computer's TPM and the PIN. If
the computer itself is stolen, the PIN is only as safe as the disk is encrypted:
[SECURITY.md](SECURITY.md). Keep
a second way into every server. This needs a desktop session, because of the window.

### Good to know

- Keep another way to sign in everywhere. The passkeys cannot be copied or backed
  up. They are lost with the TPM, when the PIN is removed, and when `root` sets a
  new one. Changing the PIN yourself keeps them.
- Websites see a security key, not a built-in one. Some may not accept it.

## In numbers

![The project in numbers. Counted anew every day, by a program.](docs/en/section-numbers.svg)

![Number of tests, lines of code and commits, with charts per day and per language](https://raw.githubusercontent.com/Rbg4445/linux-pin-tpm/stats/en.svg)

<sub>Redrawn every day and after every change by [a workflow](.github/workflows/stats.yml).</sub>

## Roadmap

Testing on more TPM chips and more websites, publishing the Arch package, the PIN at boot.

## License

MIT or Apache-2.0. `src/pinkdf.rs` and `src/pinlock.rs` were taken from
[Linux Hello](https://github.com/LinuxHello/linux-hello), changed, and are
licensed LGPL-3.0-or-later. The daemon and the command line program contain them,
so their binaries also fall under the terms of the LGPL
([LICENSE-LGPL](LICENSE-LGPL), [LICENSE-GPL](LICENSE-GPL)). The PAM module does
not contain them.
