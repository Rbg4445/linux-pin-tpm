//! PIN verification backed by a TPM 2.0 key.
//!
//! The PIN is the auth value of a signing key that never leaves the TPM. The
//! TPM itself decides whether the PIN is right, and its dictionary attack
//! protection limits guessing. v0.1 only talks to the `swtpm` simulator.

mod blob;
mod engine;
mod pin;

pub use blob::KeyBlob;
pub use engine::{Engine, LockoutStatus};
pub use pin::Pin;

use std::fmt;
use tss_esapi::constants::response_code::Tss2ResponseCodeKind;

#[derive(Debug)]
pub enum Error {
    /// The PIN does not have an acceptable format. Never sent to the TPM.
    InvalidPin,
    /// The TPM rejected the PIN and counted the failure.
    WrongPin,
    /// The TPM refuses every attempt, even with the right PIN.
    LockedOut,
    /// The key file is malformed.
    BadKeyFile,
    Io(std::io::Error),
    Tpm(tss_esapi::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidPin => write!(f, "PIN must be 6 to 12 digits"),
            Error::WrongPin => write!(f, "wrong PIN"),
            Error::LockedOut => write!(f, "TPM is in dictionary attack lockout"),
            Error::BadKeyFile => write!(f, "key file is malformed"),
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::Tpm(e) => write!(f, "TPM error: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<tss_esapi::Error> for Error {
    fn from(e: tss_esapi::Error) -> Self {
        if let tss_esapi::Error::Tss2Error(rc) = e {
            match rc.kind() {
                Some(Tss2ResponseCodeKind::AuthFail) => return Error::WrongPin,
                Some(Tss2ResponseCodeKind::Lockout) => return Error::LockedOut,
                _ => {}
            }
        }
        Error::Tpm(e)
    }
}
