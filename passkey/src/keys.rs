//! The TPM keys, behind `linux-pin-tpmd`.

use linux_pin_tpm_proto::{Op, Pin, Reply, Request, Status, client};
use std::{path::PathBuf, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    /// With the attempts that are left.
    WrongPin(u8),
    /// No more attempts for now.
    Blocked,
    NoPin,
    /// Made with a PIN that is gone.
    Stale,
    Other,
}

pub struct NewKey {
    /// x and y.
    pub point: [u8; 64],
    pub blob: Vec<u8>,
}

pub trait Keys: Send + Sync {
    fn has_pin(&self) -> bool;
    fn create(&self, pin: &Pin) -> Result<NewKey, KeyError>;
    /// Returns r and s.
    fn sign(&self, pin: &Pin, blob: &[u8], digest: &[u8; 32]) -> Result<[u8; 64], KeyError>;
}

pub struct Daemon {
    pub socket: PathBuf,
}

impl Daemon {
    fn call(&self, op: Op, pin: &Pin, data: &[u8]) -> Result<Vec<u8>, KeyError> {
        let uid = rustix::process::getuid().as_raw();
        let pin = Pin::new(String::from_utf8_lossy(pin.as_bytes()).into_owned());
        let req = Request { op, uid, admin: false, pin: pin.ok(), new_pin: None };
        let (reply, data) =
            client::call_with_data(&self.socket, &req, data, Duration::from_secs(10)).map_err(
                |e| {
                    eprintln!("cannot reach linux-pin-tpmd: {e}");
                    KeyError::Other
                },
            )?;
        match reply {
            Reply { status: Status::Ok, .. } => Ok(data),
            Reply { status: Status::WrongPin, attempts_left: 0 } => Err(KeyError::Blocked),
            Reply { status: Status::WrongPin, attempts_left } => {
                Err(KeyError::WrongPin(attempts_left))
            }
            Reply { status: Status::Blocked | Status::TpmLocked, .. } => Err(KeyError::Blocked),
            Reply { status: Status::NotEnrolled, .. } => Err(KeyError::NoPin),
            Reply { status: Status::StalePasskey, .. } => Err(KeyError::Stale),
            Reply { status, .. } => {
                eprintln!("linux-pin-tpmd: {status:?}");
                Err(KeyError::Other)
            }
        }
    }
}

impl Keys for Daemon {
    fn has_pin(&self) -> bool {
        let uid = rustix::process::getuid().as_raw();
        let req = Request { op: Op::Status, uid, admin: false, pin: None, new_pin: None };
        client::call(&self.socket, &req, Duration::from_secs(5))
            .is_ok_and(|r| matches!(r.status, Status::Ok | Status::Blocked))
    }

    fn create(&self, pin: &Pin) -> Result<NewKey, KeyError> {
        let data = self.call(Op::PasskeyCreate, pin, &[])?;
        let (point, blob) = data.split_first_chunk().ok_or(KeyError::Other)?;
        Ok(NewKey { point: *point, blob: blob.to_vec() })
    }

    fn sign(&self, pin: &Pin, blob: &[u8], digest: &[u8; 32]) -> Result<[u8; 64], KeyError> {
        let data = self.call(Op::PasskeySign, pin, &[&digest[..], blob].concat())?;
        data.try_into().map_err(|_| KeyError::Other)
    }
}
