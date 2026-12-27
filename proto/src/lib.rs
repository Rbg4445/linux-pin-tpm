//! What the daemon and its clients share. Free of TPM code, because the PAM
//! module loads it into other programs.

pub mod client;
mod language;
mod pin;
mod protocol;
pub mod shadow;

pub use language::turkish;
pub use pin::{InvalidPin, Pin};
pub use protocol::{
    MAX_DATA, Op, REPLY_LEN, REQUEST_LEN, Reply, Request, Status, append_data, read_data,
    read_message,
};
