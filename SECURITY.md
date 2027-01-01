# Security

[Türkçe](SECURITY.tr.md)

**Found a hole?** Please do not open a public issue. Use "Report a vulnerability"
in this repository's Security tab.

## Who can do what?

| Who | Can | Must not be able to |
|---|---|---|
| Another local user | Connect to the socket; fill the TPM's shared counter with wrong PINs of their own, which leaves everyone with the password for as long as they keep at it | Try or learn someone else's PIN, or see its state |
| A program in the user's account | Try PINs: blocked after 5 wrong ones in a row | Reach the TPM directly, or get `sudo` without learning the PIN |
| Someone in the user's account over SSH | Same as above. Not asking for the PIN over SSH is a convenience and can be bypassed | Same as above |
| Someone who replaces the TPM or sits in between | Make the PIN unusable | Pass off a wrong PIN as right, or learn the PIN, or have the TPM sign something else than what the PIN was typed for |
| `root` | Everything | - |

## Rules that must hold

1. The answer is "right PIN" only if the enrolled key signed random data that the
   daemon chose. The daemon checks the signature, not the TPM.
2. While a PIN is enrolled, no PIN, not even a new one, is sent to any TPM but the
   enrolled one. If the TPM changed, `root` must remove the PIN first (`remove`).
3. The TPM gets the PIN stretched with Argon2id, never the PIN itself.
4. The caller's identity comes from the kernel, not from the request. polkit's
   helper runs as root and names the user whose password it wants, not the one who
   asks; there the PAM module looks up who is at the other end of the connection.
   GDM also runs as root and names nobody. There the PIN is only offered while an open
   session of that user is the one shown on the screen GDM asks for.
5. A wrong attempt is counted before the TPM is asked. 5 wrong ones block the user
   for 5 minutes; each further block lasts twice as long (24 hours at most). Setting
   the computer's clock forward does not end a block, unless it is also restarted.
6. Time, the right PIN or `root` ends a block. Logging in with the password does not.
7. Every problem in the PAM module leads to the password; no error ever lets
   anyone in.
8. The PIN does not stay in the memory of the daemon or the PAM module. The TPM
   library does not wipe its own copies, so this depends on the `GLIBC_TUNABLES`
   line in the service file; do not remove it. KDE's lock screen does not wipe what
   was typed from its own memory, and neither does the passkey window until it
   closes; that is true for passwords as well.

9. The TPM signs with a passkey only after the PIN of the same user. Not even
   `root` gets a signature by setting a new PIN: that makes the passkeys useless.
10. Users never get `/dev/uhid` itself, with which one could create a keyboard and
    type. `linux-pin-tpm-uhid` creates one security key and nothing else, and only
    for a user who has a PIN and sits at the screen. The system gives every security
    key to that person's browser, so others must not be able to add one: the key goes
    away as soon as its owner logs out or someone else takes over the screen.

## What it does not protect against

`./setup.sh check` (`linux-pin-tpm-setup check` after installing) looks for some of this on
your computer: an unencrypted disk, files that others can change, one PIN for everything,
and a second factor that the PIN skips. It changes nothing and cannot find malware.

- **Malware in your account.** It can show a fake PIN prompt and get around the
  local session check, just as it can with a password. The right PIN resets the
  counter, so it can try a few more PINs after each login; do not choose one that
  can be guessed, such as a birthday. It can also hide the message about wrong PINs
  that `linux-pin-tpm-watch` shows, for example by turning it off in
  `~/.config/linux-pin-tpm.ini`, where the settings window keeps your choices.
- **One PIN for `sudo` and websites.** Such malware can also change how the passkey
  window is started and read the PIN you type for a website. If you use the PIN for
  `sudo`, it can then become `root`. The window for PIN settings can be imitated in
  the same way. All of this is also true for the administrator windows (`admin`).
  To avoid that, set an administrator PIN in the settings of PinGuin: then only that
  one counts there, and the normal PIN no longer does. It does not help if the malware
  sees you type that one too, for example in a terminal. Changing one of the two later
  to the same digits as the other is not noticed. Or use the PIN for only one of them:
  `./setup.sh disable sudo`.
- **The question for new versions.** Once a day `linux-pin-tpm-watch` asks GitHub for the
  number of the newest release, and only shows a message. GitHub learns the address of
  your computer and that someone there uses PinGuin. The switch is under About in the
  settings. The daemon and the PAM module never use the network.
- **After a break-in, a new password is not enough.** The PIN stays valid. Also run
  `sudo linux-pin-tpm remove --uid NUMBER` for every account, and remove its passkeys
  and SSH keys from the websites and servers. That matters most: who was `root` and
  copied the files can still use them on this computer with the old PIN, whatever you
  change here. The daemon logs who sets
  or removes a PIN.
- **Installing from a folder you can write to.** Malware in your account can change
  `setup.sh` or the built programs before you install them with `sudo`.
- **The same malware and passkeys.** It can open the PIN window for a website of
  its choice, or imitate it. Look at the website's name before you type the PIN. Even
  that does not help if it asks for the same website just before your browser does:
  then your PIN signs its login, not yours. Hardware keys share this weakness.
  Which websites have a passkey is readable in `~/.local/share/linux-pin-tpm`.
- **Websites asking silently.** A website you have a passkey for can find out that
  this computer has it without a window appearing, as with other security keys.
- **A stolen computer with an unencrypted disk.** The thief can start another system
  on it and try PINs on the TPM directly, past the daemon and its 5 attempts. The
  TPM's own limit does not stop that if its lockout password is empty, as it usually
  is: then anyone who is `root` can set the counter back. A PIN of 6 digits can then be
  found, and with it the passkeys and SSH keys can be used on that computer. Encrypt
  the disk; without that, use 12 random digits and remove the passkeys from the
  websites if the computer is lost. The disk alone, without the computer, does not
  give away the PIN, only which websites have a passkey.
  The PIN's key is not tied to the boot measurements (PCRs), so the TPM does not
  notice a changed system.
- **The moment of enrollment.** If something else sits in the TPM's place when the
  first PIN is set, nobody notices.
- **`--insecure-swtpm`.** Any program on the machine can connect to the simulator,
  copy its secrets or take its place. For tests only.
- **Other conditions in the same PAM file.** The right PIN is enough by itself. If you
  added a second factor such as `pam_u2f` or a rule such as `pam_wheel`, the PIN skips
  it. `setup.sh enable` names the modules it finds there, but does not look into files
  that are included.
- **GNOME with SELinux.** `setup.sh enable gnome` adds a rule, without which GDM cannot
  reach the daemon. It lets GDM connect to every system service that has no SELinux rules
  of its own, not only to this one. `disable gnome` removes the rule.
- **Locked accounts.** `passwd -l` also stops the PIN in `sudo`. The lock screen
  runs as the user and cannot see it; it only returns to a session that is already
  open. `pam_faillock` does not stop the PIN. When you close an account, also run
  `linux-pin-tpm remove --uid NUMBER`.
- **A half-copied PAM module.** A truncated `.so` file can crash the `sudo` that
  loads it. `setup.sh` writes the file under another name and then moves it into
  place; do the same when you copy it by hand.
- **An account deleted and created again with the same number.** Remove the PIN
  first with `linux-pin-tpm remove`.
- **A local user who keeps the daemon busy.** The daemon takes users in turn and
  keeps connections free for those with a PIN, so nobody can shut out someone
  else's PIN for good, but they can delay it by a few seconds. If the processor is
  busy too, the answer can take longer than 5 seconds; then the password is asked
  for.

## Known library advisories

- **`crypto-bigint` 0.5.5, RUSTSEC-2026-0387.** The time that calculations with
  secret numbers take can leak them. Here it only checks signatures, with a public
  key; the private key never leaves the TPM. The fixed version needs Rust 1.87, and
  Debian 13 has 1.85. Moving to `p256` 0.14 will settle it.
