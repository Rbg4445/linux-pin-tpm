# Gallery

[Back to the project](../README.md)

52 pictures. The windows and Plasma's lock screen are the real ones, drawn in memory with a pretend user; GNOME's is from a virtual machine.

## Lock screen

| The PIN box in Plasma's lock screen | Typing the PIN |
|---|---|
| ![The PIN box in Plasma's lock screen](en/lock-screen.webp) | ![Typing the PIN](en/lock-typing.webp) |

| A wrong PIN | Blocked: the password is asked for |
|---|---|
| ![A wrong PIN](en/lock-wrong.webp) | ![Blocked: the password is asked for](en/lock-blocked.webp) |

![GNOME's lock screen asks for the PIN or the password](en/gnome-lock.webp)

## Settings and guide

| The guide after installing | The guide for websites only |
|---|---|
| ![The guide after installing](en/window-guide.webp) | ![The guide for websites only](en/window-sites.webp) |

| Choosing the first PIN | A switch for each place where the PIN works |
|---|---|
| ![Choosing the first PIN](en/window-first.webp) | ![A switch for each place where the PIN works](en/window-settings.webp) |

| Changing the PIN: the current one was wrong | A PIN that is too easy is refused |
|---|---|
| ![Changing the PIN: the current one was wrong](en/window-wrong.webp) | ![A PIN that is too easy is refused](en/window-weak.webp) |

| What to do about a forgotten PIN | The PIN is blocked for now |
|---|---|
| ![What to do about a forgotten PIN](en/window-forgot.webp) | ![The PIN is blocked for now](en/window-blocked.webp) |

## Passkeys and SSH

| Creating a passkey | The passkey is saved |
|---|---|
| ![Creating a passkey](en/passkey-create.webp) | ![The passkey is saved](en/passkey-saved.webp) |

| Signing in | A wrong PIN, and the attempts left |
|---|---|
| ![Signing in](en/passkey-sign-in.webp) | ![A wrong PIN, and the attempts left](en/passkey-wrong.webp) |

| Several accounts | A passkey of an earlier PIN |
|---|---|
| ![Several accounts](en/passkey-choose.webp) | ![A passkey of an earlier PIN](en/passkey-stale.webp) |

| Creating an SSH key | Allowing a login or a signature |
|---|---|
| ![Creating an SSH key](en/ssh-create.webp) | ![Allowing a login or a signature](en/ssh-use.webp) |

## Dark desktop

| Settings on a dark desktop | The guide on a dark desktop |
|---|---|
| ![Settings on a dark desktop](en/dark-settings.webp) | ![The guide on a dark desktop](en/dark-guide.webp) |

| Signing in on a dark desktop | SSH on a dark desktop |
|---|---|
| ![Signing in on a dark desktop](en/dark-passkey.webp) | ![SSH on a dark desktop](en/dark-ssh.webp) |

## How things work

![Lock screen, sudo: you type the PIN → PAM module: checks who is asking and from where → PIN daemon: counts the attempts and asks the chip → TPM chip: signs only with the right PIN](en/how-it-works.svg)

![Website: asks for a passkey → Browser: sees an ordinary security key → PIN window: shows the website's name, asks for the PIN → TPM chip: signs only with the right PIN](en/passkey-flow.svg)

![ssh, git commit -S: wants a signature → OpenSSH: finds the key as ecdsa-sk → PIN window: opens for every login and every signature → TPM chip: signs only with the right PIN](en/ssh-flow.svg)

![How long does a block last? Each one lasts twice as long as the one before, up to 24 hours. The right PIN starts over.](en/block-times.svg)

![A wrong PIN: It is counted before the chip is even asked.; One minute later: No right PIN since? A message appears on your desktop.; Five in a row: The PIN is blocked everywhere at once: screen, sudo, sites.; Meanwhile: Your password works, as it always does.](en/wrong-pin.svg)

![KDE lock screen: on / unchanged; sudo: if you turn it on / unchanged; Administrator windows: if you turn it on / unchanged; Passkeys, SSH, Git: if you turn it on / on; Your password: keeps working / keeps working](en/install-modes.svg)

![Stops: Guessing: blocked after 5 wrong PINs; Reading the PIN from a disk without its computer; Another account trying your PIN; Using your passkeys on another computer. Does not stop: Malware in your own account; A stolen computer whose disk is not encrypted; Whoever is root already; Someone who watches you type](en/protects.svg)

![The last attempts are never used. The chip counts wrong PINs for disk encryption too. Example: a chip that allows 32.](en/attempts-kept.svg)

![Five real systems, started and restarted. checks passed in 5 virtual machines: 110 / 110; distributions passed in containers: 7 / 7; real computers tried so far: 2](en/tried-systems.svg)

## In short

| | |
|---|---|
| ![Bound to this chip. The PIN is worthless on any other computer. Copying the disk does not take it along.](en/card-chip.svg) | ![The password stays. Leave the PIN empty, or type the password right there. You never depend on the PIN.](en/card-password.svg) |

| | |
|---|---|
| ![Five tries. Then the PIN is blocked for 5 minutes, longer each time. A restart does not help.](en/card-block.svg) | ![Only for you, only here. No other account can try your PIN, and SSH logins to your computer never ask for it.](en/card-here.svg) |

| | |
|---|---|
| ![Never written down. The PIN is stretched with Argon2id and used only once. No file contains it.](en/card-stored.svg) | ![A switch for each place. Turn it on for the lock screen, sudo, administrator windows or websites, and off again.](en/card-switch.svg) |

| | |
|---|---|
| ![English and Turkish. Windows, messages and setup follow the language of your system.](en/card-language.svg) | ![Open to inspect. Written in Rust. The tests log in for real, against a simulated chip, after every change.](en/card-open.svg) |

## Titles

![PinGuin: Sign in to Linux with a PIN that your TPM chip checks](en/hero.svg)

![The chip decides. A right PIN is a signature from the TPM, not a match with a file.](en/section-how.svg)

![One command to install, one to remove. Your password works before, during and after.](en/section-install.svg)

![Back to work with a few digits. The PIN box sits in Plasma's own lock screen.](en/section-lock.svg)

![Websites without passwords. The key lives in the chip, and only your PIN wakes it.](en/section-passkeys.svg)

![The same key for servers and commits. OpenSSH and Git use it like a hardware security key.](en/section-ssh.svg)

![What it stops, and what it does not. We would rather tell you than have you find out.](en/section-security.svg)

![Tested without touching your system. Every test brings a simulated TPM of its own.](en/section-tests.svg)

![The project in numbers. Counted anew every day, by a program.](en/section-numbers.svg)

![Wanted: other computers. Two have been tried so far. Yours could be the third.](en/section-join.svg)
