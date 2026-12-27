# PinGuin

![PinGuin: sign in with a PIN that your TPM chip checks](docs/banner.svg)

[Türkçe](README.tr.md)

[![Tests](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/Rbg4445/linux-pin-tpm/actions/workflows/check.yml)
[![last commit](https://img.shields.io/github/last-commit/Rbg4445/linux-pin-tpm?label=last%20commit&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/commits/main)
[![stars](https://img.shields.io/github/stars/Rbg4445/linux-pin-tpm?style=flat&label=stars&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/stargazers)
[![open issues](https://img.shields.io/github/issues/Rbg4445/linux-pin-tpm?label=open%20issues&color=3f6f9f)](https://github.com/Rbg4445/linux-pin-tpm/issues)

PIN + penguin: sign in with a PIN on Linux, like Windows Hello: the TPM 2.0 chip in your
computer checks the PIN, and your password stays as the fallback. The commands and
files are still called `linux-pin-tpm`, the first name of this project.

![A wrong PIN is refused, the right one unlocks, and the password still works](docs/lock-screen.gif)

| Typing the PIN | Wrong PIN | After 5 wrong PINs |
|---|---|---|
| ![Four dots in the box](docs/pin-typing.png) | ![The box says the PIN is wrong](docs/pin-wrong.png) | ![The PIN is blocked, the password is asked for](docs/pin-blocked.png) |

<sub>Plasma's own lock screen in a test setup, with a pretend user
and a virtual TPM.</sub>

> [!WARNING]
> **Experimental. Keep your password login.** So far it has run on a real
> TPM chip in [one computer](#tried-on-a-real-chip). Its PIN box for the KDE lock
> screen has only been tried with Plasma 6.8.4. No independent expert has reviewed
> the code, which was written with the help of Claude, an AI.
>
> **Use it at your own risk.** It comes without any warranty, and the authors are
> not liable for any damage, such as lost data, being locked out or a break-in, as
> far as the law allows. See the [license](#license).

**Wanted: people to test it on real hardware and to review the code.** See
[CONTRIBUTING.md](CONTRIBUTING.md).

## How it works

![The PIN goes from the PAM module to the daemon and on to the TPM chip; on any problem the password is asked for](docs/how-it-works.svg)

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

![The first block lasts 5 minutes; each further one twice as long, up to 24 hours](docs/block-times.svg)

## Installation

You need a TPM 2.0, Rust 1.85 and, on Arch or CachyOS, `tpm2-tss`. Download the
repository, then run in it:

    ./setup.sh install       # builds, installs, helps you set a PIN, turns it on for the KDE lock screen
    ./setup.sh enable sudo   # for sudo too, if you like
    ./setup.sh enable admin  # and for the desktop's administrator windows (polkit)
    ./setup.sh status
    ./setup.sh report        # what to paste into a bug report
    ./setup.sh uninstall     # undoes everything

With Qt 6 and its development files, `install` ends with a short guide that asks for
your first PIN. "PinGuin" in the application menu changes it later, and has a
switch for each place that asks for the PIN. Without them the terminal asks.

| After installing | Later |
|---|---|
| ![The guide explains what the PIN does](docs/guide.png) | ![The settings have a switch for each place where the PIN works](docs/pin-settings.png) |

Run `install` again to update. The PIN box appears after you next log in. The
login screen, SSH and `system-auth` are left alone, and the password keeps
working everywhere.

**Only for websites.** `./setup.sh install passkey` sets up [passkeys](#passkeys-first-version)
and nothing else. The PAM module is not even installed (the packages below bring it, but turned off), so logging in to the
computer, `sudo` and the lock screen stay exactly as they are. This also needs Qt 6
and a C++ compiler. To update later, run the same command.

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
has an older Plasma. GNOME's lock screen is not supported; `sudo` is.

## Trying it without a TPM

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
- KDE Plasma is the only desktop with a PIN box. It adds to Plasma's lock screen
  without copying or changing KDE's files; if the box breaks, Plasma's normal
  lock screen stays.

What it protects against and what it does not: [SECURITY.md](SECURITY.md).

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

One computer does not show that it works on other chips.

## Passkeys (first version)

`./setup.sh enable passkey` shows browsers a security key that lives in the TPM.
A window asks for your PIN, and the TPM itself refuses to sign without it. This
also needs a C++ compiler and Qt 6. It was tried with Chromium and Firefox
on a demo site in the virtual test setup, and a passkey was created on
webauthn.io with a real chip.

![Creating a passkey and signing in with it in Chromium](docs/passkey.gif)

The recording shows an earlier design of the window. Today it looks like this:

| Creating a passkey | Wrong PIN | Several accounts |
|---|---|---|
| ![The window asks for the PIN](docs/passkey-create.png) | ![The window counts the attempts left](docs/passkey-wrong.png) | ![A list of two passkeys](docs/passkey-choose.png) |

![The website asks the browser, the PIN window asks you, and the TPM chip signs only with the right PIN](docs/passkey-flow.svg)

### SSH and Git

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
