//! The few libpam functions the module needs.

use libc::{c_char, c_int, c_void};
use std::{
    ffi::{CStr, CString},
    ptr::{null, null_mut},
};
use zeroize::{Zeroize, Zeroizing};

pub const PAM_SUCCESS: c_int = 0;
pub const PAM_AUTH_ERR: c_int = 7;
pub const PAM_IGNORE: c_int = 25;
pub const PAM_SERVICE: c_int = 1;
pub const PAM_RHOST: c_int = 4;
pub const PAM_AUTHTOK: c_int = 6;
pub const PAM_RUSER: c_int = 8;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_ERROR_MSG: c_int = 3;

#[repr(C)]
pub struct PamHandle {
    _opaque: [u8; 0],
}

unsafe extern "C" {
    fn pam_get_user(h: *mut PamHandle, user: *mut *const c_char, prompt: *const c_char) -> c_int;
    fn pam_get_item(h: *const PamHandle, item: c_int, out: *mut *const c_void) -> c_int;
    fn pam_set_item(h: *mut PamHandle, item: c_int, value: *const c_void) -> c_int;
    fn pam_getenv(h: *mut PamHandle, name: *const c_char) -> *const c_char;
    fn pam_get_data(h: *const PamHandle, name: *const c_char, out: *mut *const c_void) -> c_int;
    fn pam_set_data(
        h: *mut PamHandle,
        name: *const c_char,
        data: *mut c_void,
        cleanup: Option<extern "C" fn(*mut PamHandle, *mut c_void, c_int)>,
    ) -> c_int;
    fn pam_prompt(
        h: *mut PamHandle,
        style: c_int,
        response: *mut *mut c_char,
        format: *const c_char,
        ...
    ) -> c_int;
    fn pam_syslog(h: *const PamHandle, priority: c_int, format: *const c_char, ...);
    fn pam_modutil_getpwnam(h: *mut PamHandle, user: *const c_char) -> *mut libc::passwd;
}

/// # Safety
/// `argv` must hold `argc` C strings that outlive the result.
pub unsafe fn args<'a>(argc: c_int, argv: *const *const c_char) -> Vec<&'a CStr> {
    (0..usize::try_from(argc).unwrap_or(0))
        .map(|i| unsafe { CStr::from_ptr(*argv.add(i)) })
        .collect()
}

pub struct Pam(*mut PamHandle);

impl Pam {
    /// # Safety
    /// `handle` must be valid for as long as the result is used.
    pub unsafe fn new(handle: *mut PamHandle) -> Self {
        Pam(handle)
    }

    pub fn user(&self) -> Option<(CString, u32)> {
        let mut name = null();
        if unsafe { pam_get_user(self.0, &mut name, null()) } != PAM_SUCCESS || name.is_null() {
            return None;
        }
        let entry = unsafe { pam_modutil_getpwnam(self.0, name) };
        if entry.is_null() {
            return None;
        }
        Some(unsafe { (CStr::from_ptr(name).to_owned(), (*entry).pw_uid) })
    }

    /// Only for items that are strings.
    pub fn item(&self, item: c_int) -> Option<CString> {
        let mut value = null();
        let ok = unsafe { pam_get_item(self.0, item, &mut value) } == PAM_SUCCESS;
        (ok && !value.is_null()).then(|| unsafe { CStr::from_ptr(value.cast()) }.to_owned())
    }

    /// From the environment that the session will get.
    pub fn variable(&self, name: &CStr) -> Option<CString> {
        let value = unsafe { pam_getenv(self.0, name.as_ptr()) };
        (!value.is_null()).then(|| unsafe { CStr::from_ptr(value) }.to_owned())
    }

    pub fn set_password(&self, password: &CStr) {
        // libpam makes its own copy, and wipes it at the end.
        unsafe { pam_set_item(self.0, PAM_AUTHTOK, password.as_ptr().cast()) };
    }

    pub fn set_flag(&self, name: &CStr) {
        // The value only has to be non-null; it is never dereferenced.
        let marker = std::ptr::dangling_mut::<c_void>();
        unsafe { pam_set_data(self.0, name.as_ptr(), marker, None) };
    }

    pub fn has_flag(&self, name: &CStr) -> bool {
        let mut value = null();
        unsafe { pam_get_data(self.0, name.as_ptr(), &mut value) == PAM_SUCCESS }
    }

    /// The answer includes its terminating nul.
    pub fn ask_secret(&self, prompt: &CStr) -> Option<Zeroizing<Vec<u8>>> {
        let mut answer: *mut c_char = null_mut();
        let ok = unsafe {
            pam_prompt(self.0, PAM_PROMPT_ECHO_OFF, &mut answer, c"%s".as_ptr(), prompt.as_ptr())
        } == PAM_SUCCESS;
        if answer.is_null() {
            return None;
        }
        // Copy it, then wipe and free the original.
        let copy = Zeroizing::new(unsafe { CStr::from_ptr(answer) }.to_bytes_with_nul().to_vec());
        unsafe {
            std::slice::from_raw_parts_mut(answer.cast::<u8>(), copy.len()).zeroize();
            libc::free(answer.cast());
        }
        ok.then_some(copy)
    }

    pub fn error(&self, text: &CStr) {
        unsafe { pam_prompt(self.0, PAM_ERROR_MSG, null_mut(), c"%s".as_ptr(), text.as_ptr()) };
    }

    pub fn log(&self, priority: c_int, text: &CStr) {
        let user = self.user().map(|(name, _)| name).unwrap_or_default();
        unsafe {
            pam_syslog(self.0, priority, c"%s for %s".as_ptr(), text.as_ptr(), user.as_ptr())
        };
    }
}
