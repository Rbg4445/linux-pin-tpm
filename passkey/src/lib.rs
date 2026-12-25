//! A FIDO2 security key in software: browsers talk to it as to one on USB.
//!
//! [`hid`] splits messages into USB reports, [`ctap`] understands them,
//! [`store`] remembers which passkeys there are, [`dialog`] asks for the PIN.
//! The keys themselves are in the TPM and only used by `linux-pin-tpmd`.

pub mod ctap;
pub mod dialog;
pub mod hid;
pub mod keys;
pub mod store;

pub const DEVICE_SOCKET: &str = "/run/linux-pin-tpm-uhid/socket";
