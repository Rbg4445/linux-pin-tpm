//! What the daemon and its clients share. Free of TPM code, because the PAM
//! module loads it into other programs.

pub mod client;
mod pin;
mod protocol;

pub use pin::{InvalidPin, Pin};
pub use protocol::{Op, REPLY_LEN, REQUEST_LEN, Reply, Request, Status, read_message};
