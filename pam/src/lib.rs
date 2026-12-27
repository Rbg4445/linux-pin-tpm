//! `auth sufficient pam_linux_pin_tpm.so [socket=PATH] [login]`
//!
//! `login`: for the login screen, where nobody has a session yet. Never use it
//! for a service that can be reached over the network. If the user's password is
//! stored, the right PIN fetches it, and the modules after this one check it and
//! open the keyring and the wallet with it, as if it had been typed.
//!
//! Every problem ends in `PAM_IGNORE`, which leaves the decision to the next
//! module, normally the password. Success is returned for one thing only: the
//! daemon said the PIN is right.

mod ffi;
mod peer;
mod session;

use ffi::{Pam, PamHandle};
use libc::{c_char, c_int};
use linux_pin_tpm_proto::{Op, Pin, Request, Status, client, shadow, turkish};
use std::{
    ffi::CStr,
    panic,
    path::{Path, PathBuf},
    time::Duration,
};
use zeroize::Zeroizing;

/// Set once this module has let the user in.
const GRANTED: &CStr = c"linux_pin_tpm_granted";

/// What the daemon says is left when no wrong PIN was tried.
const ATTEMPTS: u8 = 5;

/// # Safety
/// Called by libpam with a valid handle and `argc` valid arguments.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_authenticate(
    pamh: *mut PamHandle,
    _flags: c_int,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    // Unwinding into C is undefined behaviour.
    panic::catch_unwind(|| {
        let pam = unsafe { Pam::new(pamh) };
        authenticate(&pam, &unsafe { ffi::args(argc, argv) })
    })
    .unwrap_or(ffi::PAM_IGNORE)
}

/// There is nothing to set up. Failed attempts are deliberately not cleared
/// after a login with the password: sudo has changed `PAM_USER` to the target
/// user by the time it calls this, so that would clear someone else's.
///
/// # Safety
/// See [`pam_sm_authenticate`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_setcred(
    pamh: *mut PamHandle,
    _flags: c_int,
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
    // With `sufficient`, success ends the stack. Do that only if we also ended
    // it before; otherwise the other modules must get their turn.
    let granted = panic::catch_unwind(|| unsafe { Pam::new(pamh) }.has_flag(GRANTED));
    if granted.unwrap_or(false) { ffi::PAM_SUCCESS } else { ffi::PAM_IGNORE }
}

fn authenticate(pam: &Pam, args: &[&CStr]) -> c_int {
    let socket = socket(args);
    let Some((name, uid)) = pam.user() else {
        return ffi::PAM_IGNORE;
    };
    if !may_use_pin(pam, &name, uid, args) {
        return ffi::PAM_IGNORE;
    }
    // Our box on the lock screen knows the English words and translates them itself.
    let turkish = pam.item(ffi::PAM_SERVICE).as_deref() != Some(c"kde") && turkish();
    let say = |english: &'static CStr, other: &'static CStr| if turkish { other } else { english };
    let before = match ask(&socket, Op::Status, uid, None, 2) {
        Some((Status::Ok, left)) => left,
        Some((Status::Blocked, _)) => {
            pam.error(say(
                c"PIN is blocked after too many wrong attempts. Use your password.",
                c"Çok fazla yanlış PIN girildi, PIN engellendi. Şifreni kullan.",
            ));
            return ffi::PAM_IGNORE;
        }
        _ => return ffi::PAM_IGNORE,
    };
    let Some(answer) = pam.ask_secret(say(c"PIN (or password): ", c"PIN (veya şifre): ")) else {
        return ffi::PAM_IGNORE;
    };
    let Ok(answer) = CStr::from_bytes_with_nul(&answer) else {
        return ffi::PAM_IGNORE;
    };
    if answer.is_empty() {
        return ffi::PAM_IGNORE;
    }
    let pin = answer.to_str().ok().and_then(|s| Pin::new(s.to_owned()).ok());
    let Some(pin) = pin else {
        // Not a PIN, so it is the password. Hand it on (`try_first_pass`).
        pam.set_password(answer);
        return ffi::PAM_IGNORE;
    };
    let (answer, stored) = if unsafe { libc::getuid() } == 0 && args.contains(&c"login") {
        ask_login(&socket, uid, pin)
    } else {
        (ask(&socket, Op::Verify, uid, Some(pin), 5), Zeroizing::new(Vec::new()))
    };
    match answer {
        Some((Status::Ok, _)) => {
            let password = current_password(&name, &stored);
            if password.is_none() {
                pam.set_flag(GRANTED);
            }
            pam.log(libc::LOG_NOTICE, c"PIN accepted");
            if before < ATTEMPTS {
                pam.error(say(
                    c"Wrong PINs were tried before this one. If that was not you, change your password and PIN.",
                    c"Bundan önce yanlış PIN denendi. Sen değilsen şifreni ve PIN'ini değiştir.",
                ));
            }
            let Some(password) = password else {
                if !stored.is_empty() {
                    pam.log(libc::LOG_WARNING, c"stored password is out of date");
                    pam.error(say(
                        c"Your password has changed, so the keyring stays locked. Store it again with: linux-pin-tpm-setup enable keyring",
                        c"Şifren değişmiş, bu yüzden anahtarlık kilitli kaldı. Yeniden sakla: linux-pin-tpm-setup enable keyring",
                    ));
                }
                return ffi::PAM_SUCCESS;
            };
            // The next modules check it and use it.
            pam.set_password(password);
            ffi::PAM_IGNORE
        }
        Some((Status::WrongPin, left)) => {
            pam.log(libc::LOG_NOTICE, c"wrong PIN");
            pam.error(match left {
                0 => say(
                    c"Wrong PIN. It is now blocked; use your password.",
                    c"PIN yanlış ve engellendi. Şifreni kullan.",
                ),
                1 => say(c"Wrong PIN, 1 attempt left.", c"PIN yanlış, 1 deneme hakkın kaldı."),
                2 => say(c"Wrong PIN, 2 attempts left.", c"PIN yanlış, 2 deneme hakkın kaldı."),
                _ => say(c"Wrong PIN.", c"PIN yanlış."),
            });
            ffi::PAM_AUTH_ERR
        }
        Some((Status::WrongTpm, _)) => {
            pam.error(say(
                c"The TPM has changed since the PIN was set. Use your password, then set a new PIN.",
                c"PIN belirlendikten sonra TPM değişmiş. Şifreni kullan, sonra yeni PIN belirle.",
            ));
            ffi::PAM_IGNORE
        }
        _ => {
            pam.error(say(
                c"The PIN cannot be checked right now. Use your password.",
                c"PIN şu an denetlenemiyor. Şifreni kullan.",
            ));
            ffi::PAM_IGNORE
        }
    }
}

/// True after `passwd -l`, which administrators use to shut someone out. Only
/// root can see that. A lock screen runs as the user, so there it is not known;
/// but it only gives back a session that is already open.
fn password_locked(name: &CStr) -> bool {
    let mut entry: libc::spwd = unsafe { std::mem::zeroed() };
    let mut buffer = Zeroizing::new([0; 4096]);
    let mut found = std::ptr::null_mut();
    let result = unsafe {
        libc::getspnam_r(name.as_ptr(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found)
    };
    // No entry: the account comes from elsewhere, for example LDAP. But if root
    // cannot tell, the password decides.
    if result != 0 && result != libc::ENOENT {
        return unsafe { libc::geteuid() } == 0;
    }
    result == 0
        && !found.is_null()
        && !entry.sp_pwdp.is_null()
        && matches!(unsafe { *entry.sp_pwdp } as u8, b'!' | b'*')
}

/// A PIN is short, so it only counts for the account's owner at this machine.
fn may_use_pin(pam: &Pam, name: &CStr, uid: u32, args: &[&CStr]) -> bool {
    let caller = unsafe { libc::getuid() };
    let login = caller == 0 && args.contains(&c"login");
    // `su alice` or `sudo` by bob must not reach alice's PIN. Programs that run
    // as root have to say who is asking; sudo does. polkit names the user whose
    // password it wants instead, whoever asked, so there we look for ourselves.
    let asking = pam.item(ffi::PAM_RUSER).filter(|r| !r.is_empty());
    if caller == 0
        && pam.item(ffi::PAM_SERVICE).is_some_and(|s| s.as_c_str() == c"polkit-1")
        && !peer::of(libc::STDIN_FILENO).is_some_and(|p| p.uid == uid && !session::is_remote(p.pid))
    {
        return false;
    }
    uid != 0
        && match asking {
            Some(asking) => asking.as_c_str() == name && (caller == 0 || caller == uid),
            None => login || caller == uid,
        }
        && pam.item(ffi::PAM_RHOST).is_none_or(|h| h.is_empty())
        && !password_locked(name)
        && (login || session::is_local(uid, None))
}

fn ask(socket: &Path, op: Op, uid: u32, pin: Option<Pin>, seconds: u64) -> Option<(Status, u8)> {
    let req = Request { op, uid, pin, new_pin: None };
    let reply = client::call(socket, &req, Duration::from_secs(seconds)).ok()?;
    Some((reply.status, reply.attempts_left))
}

/// Like [`ask`] with `Op::Login`; the second part is what was stored, if anything.
fn ask_login(socket: &Path, uid: u32, pin: Pin) -> (Option<(Status, u8)>, Zeroizing<Vec<u8>>) {
    let req = Request { op: Op::Login, uid, pin: Some(pin), new_pin: None };
    // Longer than for the PIN alone: the TPM has twice as much to do.
    match client::call_with_data(socket, &req, &[], Duration::from_secs(10)) {
        Ok((reply, data)) => (Some((reply.status, reply.attempts_left)), Zeroizing::new(data)),
        Err(_) => (None, Zeroizing::new(Vec::new())),
    }
}

/// The stored password, unless the account has another one by now. A wrong one
/// would make the login fail in spite of the right PIN.
fn current_password<'a>(name: &CStr, stored: &'a [u8]) -> Option<&'a CStr> {
    let (tag, password) = stored.split_first_chunk::<{ shadow::TAG_LEN }>()?;
    if shadow::password_tag(name)? != *tag {
        return None;
    }
    CStr::from_bytes_with_nul(password).ok().filter(|p| !p.is_empty())
}

fn socket(args: &[&CStr]) -> PathBuf {
    args.iter()
        .find_map(|a| a.to_str().ok()?.strip_prefix("socket="))
        .unwrap_or(client::DEFAULT_SOCKET)
        .into()
}
