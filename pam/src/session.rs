//! Is the user sitting at this machine? Asked from logind.

use libc::{c_char, c_int, pid_t, uid_t};
use std::{ffi::CStr, ptr::null_mut};

unsafe extern "C" {
    fn sd_pid_get_session(pid: pid_t, session: *mut *mut c_char) -> c_int;
    fn sd_session_is_remote(session: *const c_char) -> c_int;
    fn sd_session_get_seat(session: *const c_char, seat: *mut *mut c_char) -> c_int;
    fn sd_uid_get_sessions(uid: uid_t, active: c_int, sessions: *mut *mut *mut c_char) -> c_int;
}

/// True if the user has a session on this machine's screen (or on this one, if
/// there are several and `only` names a seat) right now, and this
/// process is not known to be part of a remote one.
///
/// This decides where a PIN is offered; it is no security boundary. Someone
/// logged in as the user over SSH can start a program outside their session
/// (`systemd-run --user`) or ask the daemon directly. A process without a session
/// has to be accepted, since desktop programs run like that.
pub fn is_local(uid: u32, only: Option<&CStr>) -> bool {
    if is_remote(0) {
        return false;
    }
    let mut list: *mut *mut c_char = null_mut();
    let count = unsafe { sd_uid_get_sessions(uid, 1, &mut list) };
    if list.is_null() {
        return false;
    }
    let mut local = false;
    for i in 0..usize::try_from(count).unwrap_or(0) {
        let session = unsafe { *list.add(i) };
        local |= unsafe { on_a_seat(CStr::from_ptr(session), only) };
        unsafe { libc::free(session.cast()) };
    }
    unsafe { libc::free(list.cast()) };
    local
}

/// True if this process (0: we) is part of a session that is not on this machine.
pub fn is_remote(pid: pid_t) -> bool {
    let mut session = null_mut();
    if unsafe { sd_pid_get_session(pid, &mut session) } < 0 || session.is_null() {
        return false;
    }
    let remote = unsafe { sd_session_is_remote(session) };
    unsafe { libc::free(session.cast()) };
    remote != 0
}

fn on_a_seat(session: &CStr, only: Option<&CStr>) -> bool {
    let mut seat = null_mut();
    let has_seat = unsafe { sd_session_get_seat(session.as_ptr(), &mut seat) } >= 0
        && !seat.is_null()
        && only.is_none_or(|only| unsafe { CStr::from_ptr(seat) } == only);
    unsafe { libc::free(seat.cast()) };
    has_seat && unsafe { sd_session_is_remote(session.as_ptr()) } == 0
}
