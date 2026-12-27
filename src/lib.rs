//! PIN verification backed by a TPM 2.0 key.
//!
//! The PIN is the auth value of a signing key that never leaves the TPM. The
//! TPM itself decides whether the PIN is right, and its dictionary attack
//! protection limits guessing.
//!
//! [`Service`] adds who may do what and a per-user attempt limit; [`daemon`]
//! exposes it on a Unix socket and [`client`] talks to it.

mod blob;
pub mod daemon;
mod engine;
mod notice;
pub mod pinkdf;
mod pinlock;
mod service;
pub mod settings;
mod store;
mod turns;

pub use blob::{KeyBlob, Passkey, SealedSecret};
pub use engine::{Engine, LockoutStatus, TpmSource};
pub use linux_pin_tpm_proto::{Op, Pin, Reply, Request, Status, client, shadow, turkish};
pub use service::{MAX_FAILURES, Service};

use std::fmt;
use tss_esapi::constants::response_code::Tss2ResponseCodeKind;

#[derive(Debug)]
pub enum Error {
    /// The TPM rejected the PIN and counted the failure.
    WrongPin,
    /// The TPM refuses every attempt, even with the right PIN.
    LockedOut,
    /// The key file is malformed.
    BadKeyFile,
    /// This is not the TPM the key was made on, or something poses as it.
    WrongTpm,
    /// The passkey was made with a PIN that no longer exists.
    StalePasskey,
    Io(std::io::Error),
    Tpm(tss_esapi::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::WrongPin => write!(f, "wrong PIN"),
            Error::LockedOut => write!(f, "TPM is in dictionary attack lockout"),
            Error::BadKeyFile => write!(f, "key file is malformed"),
            Error::WrongTpm => write!(f, "this is not the TPM that holds the key"),
            Error::StalePasskey => write!(f, "the passkey belongs to a PIN that is gone"),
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
