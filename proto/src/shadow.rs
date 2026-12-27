//! Recognizes whether an account still has the password that was stored for it.

use std::ffi::CStr;
use zeroize::Zeroizing;

pub const TAG_LEN: usize = 16;

/// The end of the account's password hash, which is new with every password.
/// Only root can read it. `None` if there is no password, or it is kept elsewhere.
pub fn password_tag(user: &CStr) -> Option<[u8; TAG_LEN]> {
    let mut entry: libc::spwd = unsafe { std::mem::zeroed() };
    let mut buffer = Zeroizing::new([0; 4096]);
    let mut found = std::ptr::null_mut();
    let result = unsafe {
        libc::getspnam_r(user.as_ptr(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found)
    };
    if result != 0 || found.is_null() || entry.sp_pwdp.is_null() {
        return None;
    }
    tag(unsafe { CStr::from_ptr(entry.sp_pwdp) }.to_bytes())
}

fn tag(hash: &[u8]) -> Option<[u8; TAG_LEN]> {
    // Locked accounts have a "!" in front, and no login at all.
    if hash.first() != Some(&b'$') {
        return None;
    }
    hash.last_chunk().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_real_hash_has_a_tag() {
        assert_eq!(tag(b"$y$j9T$salt$0123456789abcdefghij"), Some(*b"456789abcdefghij"));
        for none in [&b""[..], b"*", b"!", b"$6$short", b"!$y$j9T$salt$0123456789abcdefghij"] {
            assert_eq!(tag(none), None);
        }
    }
}
