//! `auth sufficient pam_linux_pin_tpm.so [socket=PATH]`
//!
//! Every problem ends in `PAM_IGNORE`, which leaves the decision to the next
//! module, normally the password. Success is returned for one thing only: the
//! daemon said the PIN is right.

mod ffi;
mod session;

use ffi::{Pam, PamHandle};
use libc::{c_char, c_int};
use linux_pin_tpm_proto::{Op, Pin, Request, Status, client};
use std::{ffi::CStr, panic, path::PathBuf, time::Duration};

/// Shows that authentication really ran in this PAM transaction.
const ASKED: &CStr = c"linux_pin_tpm_asked";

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
        authenticate(&pam, socket(unsafe { ffi::args(argc, argv) }))
    })
    .unwrap_or(ffi::PAM_IGNORE)
}

/// Applications call this after authentication succeeded, by any module.
///
/// # Safety
/// See [`pam_sm_authenticate`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_setcred(
    pamh: *mut PamHandle,
    flags: c_int,
    argc: c_int,
    argv: *const *const c_char,
) -> c_int {
    let _ = panic::catch_unwind(|| {
        let pam = unsafe { Pam::new(pamh) };
        // Without ASKED, `sudo` with NOPASSWD would clear the counter for
        // someone who has proved nothing.
        if flags & ffi::PAM_DELETE_CRED == 0 && pam.has_flag(ASKED) {
            if let Some((_, uid)) = pam.user() {
                // The daemon allows this to root only. A lock screen runs as
                // the user, so there the counter stays.
                let _ = ask(&socket(unsafe { ffi::args(argc, argv) }), Op::Reset, uid, None, 2);
            }
        }
    });
    ffi::PAM_SUCCESS
}

fn authenticate(pam: &Pam, socket: PathBuf) -> c_int {
    let Some((name, uid)) = pam.user() else {
        return ffi::PAM_IGNORE;
    };
    pam.set_flag(ASKED);
    if !may_use_pin(pam, &name, uid) {
        return ffi::PAM_IGNORE;
    }
    match ask(&socket, Op::Status, uid, None, 2) {
        Some((Status::Ok, _)) => {}
        Some((Status::Blocked, _)) => {
            pam.error(c"PIN is blocked after too many wrong attempts. Use your password.");
            return ffi::PAM_IGNORE;
        }
        _ => return ffi::PAM_IGNORE,
    }
    let Some(answer) = pam.ask_secret(c"PIN (or password): ") else {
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
    match ask(&socket, Op::Verify, uid, Some(pin), 5) {
        Some((Status::Ok, _)) => {
            pam.log(libc::LOG_NOTICE, c"PIN accepted");
            ffi::PAM_SUCCESS
        }
        Some((Status::WrongPin, left)) => {
            pam.log(libc::LOG_NOTICE, c"wrong PIN");
            pam.error(match left {
                0 => c"Wrong PIN. It is now blocked; use your password.",
                1 => c"Wrong PIN, 1 attempt left.",
                2 => c"Wrong PIN, 2 attempts left.",
                _ => c"Wrong PIN.",
            });
            ffi::PAM_AUTH_ERR
        }
        _ => {
            pam.error(c"The PIN cannot be checked right now. Use your password.");
            ffi::PAM_IGNORE
        }
    }
}

/// A PIN is short, so it only counts for the account's owner at this machine.
fn may_use_pin(pam: &Pam, name: &CStr, uid: u32) -> bool {
    let caller = unsafe { libc::getuid() };
    uid != 0
        // `su alice` by bob must not reach alice's PIN.
        && (caller == 0 || caller == uid)
        && pam.item(ffi::PAM_RUSER).is_none_or(|r| r.is_empty() || r.as_c_str() == name)
        && pam.item(ffi::PAM_RHOST).is_none_or(|h| h.is_empty())
        && session::is_local(uid)
}

fn ask(socket: &PathBuf, op: Op, uid: u32, pin: Option<Pin>, seconds: u64) -> Option<(Status, u8)> {
    let req = Request { op, uid, pin, new_pin: None };
    let reply = client::call(socket, &req, Duration::from_secs(seconds)).ok()?;
    Some((reply.status, reply.attempts_left))
}

fn socket(args: Vec<&CStr>) -> PathBuf {
    args.iter()
        .find_map(|a| a.to_str().ok()?.strip_prefix("socket="))
        .unwrap_or(client::DEFAULT_SOCKET)
        .into()
}
