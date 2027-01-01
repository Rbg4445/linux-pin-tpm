# Contributing

Issues and pull requests are welcome, in English or Turkish.

## Test it on a real TPM

This is what the project needs most: so far it has run on only two real chips.

**Before you start**

- Use a computer you can afford to repair. Make sure your password works, and keep
  a root shell open until you have checked `sudo` and the lock screen.
- **If BitLocker or a LUKS PIN uses the same TPM, have the recovery key at hand.**
  They share the TPM's attempt counter. The daemon leaves the last quarter of the
  attempts alone, but no one has tried that on a real chip yet.
- Do not use a PIN that you use elsewhere.

**Steps**

1. `./setup.sh install`, then `./setup.sh status`
2. `linux-pin-tpm verify` with the right PIN, then once with a wrong one
3. Lock the screen and unlock it with the PIN, then with the password
4. Restart the computer and try the PIN again
5. `./setup.sh uninstall`, then check that the password works as before

**Report** with the [short form](https://github.com/Rbg4445/linux-pin-tpm/issues/new?template=tried-it.yml) what worked, what did not and how long a PIN took, with:

- the output of `./setup.sh report`: versions, computer model, TPM, the daemon's log
- how you use the TPM otherwise, for example for disk encryption

Read the output before you post it, and never post your PIN or password.

## Review the code

Start with the rules in [SECURITY.md](SECURITY.md) and try to break one. The
sensitive parts are small:

| File | What to look for |
|---|---|
| `pam/src/lib.rs` | Can anything but the right PIN let someone in, or crash `sudo`? |
| `src/service.rs`, `src/daemon.rs`, `src/turns.rs` | Who may ask what; can one user harm another? |
| `src/pinlock.rs`, `src/pinkdf.rs` | Counting attempts, stretching the PIN |
| `setup.sh` | Can it leave a system without a working password login? |

Report holes as described there, not in a public issue.

## Change the code

- `cargo fmt --all --check` and `cargo test --workspace`
  must pass. The tests need `swtpm`, not a TPM, and must not run as root.
- Changes to `setup.sh`: `tests/setup.sh`, which works on copies of PAM files.
- Changes to the PAM module: `sudo tests/pam.py`, which logs in a made-up user through
  libpam, in namespaces of its own.
- Changes to the packages: `tests/distribution.sh`, only in a container. A push to a
  branch `try/...` runs it on seven distributions.
- Changes to the PIN box: `kde/test/run.sh` (needs Plasma 6 and `qmltestrunner`).
- A fix for a bug comes with a test that fails without it.
- If you used an AI, say so, and send only what you understand and have tested.
- Contributions are licensed like the file they change; see the README.
