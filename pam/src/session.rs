//! Is the user sitting at this machine? Asked from logind.

use libc::{c_char, c_int, pid_t, uid_t};
use std::{ffi::CStr, ptr::null_mut};

unsafe extern "C" {
    fn sd_pid_get_session(pid: pid_t, session: *mut *mut c_char) -> c_int;
    fn sd_session_is_remote(session: *const c_char) -> c_int;
    fn sd_session_get_seat(session: *const c_char, seat: *mut *mut c_char) -> c_int;
    fn sd_uid_get_sessions(uid: uid_t, active: c_int, sessions: *mut *mut *mut c_char) -> c_int;
}

/// True if the user has a session on this machine's screen right now, and this
/// process is not part of a remote one. Unknown counts as remote.
///
/// This stops a stolen SSH login from trying PINs. It is no barrier against
/// code that already runs in the user's local session.
pub fn is_local(uid: u32) -> bool {
    let mut own = null_mut();
    if unsafe { sd_pid_get_session(0, &mut own) } >= 0 && !own.is_null() {
        let remote = unsafe { sd_session_is_remote(own) };
        unsafe { libc::free(own.cast()) };
        if remote != 0 {
            return false;
        }
    }
    let mut list: *mut *mut c_char = null_mut();
    let count = unsafe { sd_uid_get_sessions(uid, 1, &mut list) };
    if list.is_null() {
        return false;
    }
    let mut local = false;
    for i in 0..usize::try_from(count).unwrap_or(0) {
        let session = unsafe { *list.add(i) };
        local |= unsafe { on_a_seat(CStr::from_ptr(session)) };
        unsafe { libc::free(session.cast()) };
    }
    unsafe { libc::free(list.cast()) };
    local
}

fn on_a_seat(session: &CStr) -> bool {
    let mut seat = null_mut();
    let has_seat =
        unsafe { sd_session_get_seat(session.as_ptr(), &mut seat) } >= 0 && !seat.is_null();
    unsafe { libc::free(seat.cast()) };
    has_seat && unsafe { sd_session_is_remote(session.as_ptr()) } == 0
}
