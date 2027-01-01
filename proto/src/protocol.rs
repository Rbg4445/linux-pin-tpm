//! Fixed-size messages, one request and one reply per connection.

use crate::Pin;
use std::{
    io::{self, Read},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

const VERSION: u8 = 3;
/// Set in the byte of the operation when it is about the administrator PIN.
const ADMIN: u8 = 0x80;
const PIN_FIELD: usize = 1 + 12;
pub const REQUEST_LEN: usize = 2 + 4 + 2 * PIN_FIELD;
pub const REPLY_LEN: usize = 2;
/// Data that follows the messages about passkeys, after its length (u16).
pub const MAX_DATA: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Check `pin`.
    Verify = 1,
    /// Set `new_pin`. Needs the current `pin` unless the caller is root. The first
    /// administrator PIN needs root and, as `pin`, the normal PIN, which must differ.
    SetPin = 2,
    /// Report whether a PIN is set and how many attempts are left.
    Status = 3,
    /// Forget failed attempts. Root only.
    Reset = 4,
    /// Delete the PIN, and with the normal one also the administrator PIN. Root only.
    Remove = 5,
    /// Create a key for a website. Needs the `pin`, only for the caller.
    /// The reply carries the public key (x and y) and the key's blob.
    PasskeyCreate = 6,
    /// Sign with such a key. The request carries a 32-byte digest and the blob,
    /// the reply the signature (r and s).
    PasskeySign = 7,
    /// Wrong PINs the user has not heard about, in place of the attempts left.
    /// Each is reported once. Only for the caller.
    WrongPins = 8,
}

impl Op {
    /// Whether data follows the request and the reply.
    pub fn has_data(self) -> bool {
        matches!(self, Op::PasskeyCreate | Op::PasskeySign)
    }
}

#[derive(Debug)]
pub struct Request {
    pub op: Op,
    /// The account the request is about, which may differ from the caller.
    pub uid: u32,
    /// About the second PIN, which only counts for becoming administrator. Once it is
    /// set, the normal one no longer does.
    pub admin: bool,
    pub pin: Option<Pin>,
    pub new_pin: Option<Pin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok = 0,
    WrongPin = 1,
    /// Too many failures for this user; it ends by itself after a while.
    Blocked = 2,
    /// The TPM is locked, or so close to it that no attempt is allowed.
    TpmLocked = 3,
    NotEnrolled = 4,
    Denied = 5,
    Invalid = 6,
    Failed = 7,
    /// The new PIN is too easy to guess.
    WeakPin = 8,
    /// The TPM is not the one that holds the key.
    WrongTpm = 9,
    /// The passkey belongs to a PIN that no longer exists.
    StalePasskey = 10,
    /// The administrator PIN would be the same as the normal one.
    SamePin = 11,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply {
    pub status: Status,
    pub attempts_left: u8,
}

impl Request {
    /// Writes into the caller's buffer: returning an array would leave a copy
    /// of the PIN behind on the stack.
    pub fn encode(&self, out: &mut [u8; REQUEST_LEN]) {
        out.fill(0);
        out[0] = VERSION;
        out[1] = self.op as u8 | if self.admin { ADMIN } else { 0 };
        out[2..6].copy_from_slice(&self.uid.to_be_bytes());
        for (field, pin) in out[6..].chunks_exact_mut(PIN_FIELD).zip([&self.pin, &self.new_pin]) {
            if let Some(pin) = pin {
                let pin = pin.as_bytes();
                field[0] = pin.len() as u8;
                field[1..=pin.len()].copy_from_slice(pin);
            }
        }
    }

    pub fn decode(data: &[u8; REQUEST_LEN]) -> Option<Self> {
        if data[0] != VERSION {
            return None;
        }
        let op = match data[1] & !ADMIN {
            1 => Op::Verify,
            2 => Op::SetPin,
            3 => Op::Status,
            4 => Op::Reset,
            5 => Op::Remove,
            6 => Op::PasskeyCreate,
            7 => Op::PasskeySign,
            8 => Op::WrongPins,
            _ => return None,
        };
        let mut pins = data[6..].chunks_exact(PIN_FIELD).map(decode_pin);
        Some(Request {
            op,
            admin: data[1] & ADMIN != 0,
            uid: u32::from_be_bytes(data[2..6].try_into().ok()?),
            pin: pins.next()??,
            new_pin: pins.next()??,
        })
    }
}

/// `None` is malformed, `Some(None)` is an absent PIN.
fn decode_pin(field: &[u8]) -> Option<Option<Pin>> {
    match usize::from(field[0]) {
        0 => Some(None),
        len => {
            let text = std::str::from_utf8(field.get(1..=len)?).ok()?;
            Some(Some(Pin::new(text.to_owned()).ok()?))
        }
    }
}

impl Reply {
    pub fn encode(self) -> [u8; REPLY_LEN] {
        [self.status as u8, self.attempts_left]
    }

    pub fn decode(data: [u8; REPLY_LEN]) -> Option<Self> {
        let status = match data[0] {
            0 => Status::Ok,
            1 => Status::WrongPin,
            2 => Status::Blocked,
            3 => Status::TpmLocked,
            4 => Status::NotEnrolled,
            5 => Status::Denied,
            6 => Status::Invalid,
            7 => Status::Failed,
            8 => Status::WeakPin,
            9 => Status::WrongTpm,
            10 => Status::StalePasskey,
            11 => Status::SamePin,
            _ => return None,
        };
        Some(Reply { status, attempts_left: data[1] })
    }
}

/// Appends `data` with its length in front.
pub fn append_data(message: &mut Vec<u8>, data: &[u8]) {
    let len = u16::try_from(data.len()).expect("data fits in u16");
    message.extend(len.to_be_bytes());
    message.extend(data);
}

pub fn read_data(stream: &UnixStream, timeout: Duration) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let mut len = [0; 2];
    read_message(stream, &mut len, timeout)?;
    let len = usize::from(u16::from_be_bytes(len));
    if len > MAX_DATA {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len];
    read_message(stream, &mut data, deadline.saturating_duration_since(Instant::now()))?;
    Ok(data)
}

/// `read_exact` with one deadline for the whole message, so a peer cannot
/// stretch it by sending a byte at a time.
pub fn read_message(
    mut stream: &UnixStream,
    mut buf: &mut [u8],
    timeout: Duration,
) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    while !buf.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        match stream.read(buf) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => buf = &mut buf[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                return Err(io::ErrorKind::TimedOut.into());
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(req: Request) -> [u8; REQUEST_LEN] {
        let mut out = [0; REQUEST_LEN];
        req.encode(&mut out);
        out
    }

    fn pin(s: &str) -> Option<Pin> {
        Some(Pin::new(s.into()).unwrap())
    }

    #[test]
    fn request_round_trip() {
        for admin in [false, true] {
            let (old, new) = (pin("123456"), pin("123456789012"));
            let req = Request { op: Op::SetPin, uid: 1000, admin, pin: old, new_pin: new };
            let back = Request::decode(&encoded(req)).unwrap();
            assert_eq!((back.op, back.uid, back.admin), (Op::SetPin, 1000, admin));
            assert_eq!(back.pin.unwrap().as_bytes(), b"123456");
            assert_eq!(back.new_pin.unwrap().as_bytes(), b"123456789012");
        }
    }

    #[test]
    fn malformed_requests_are_rejected() {
        let (pin, new_pin) = (pin("123456"), None);
        let good = encoded(Request { op: Op::Verify, uid: 1, admin: false, pin, new_pin });
        assert!(Request::decode(&good).is_some());
        for (index, value) in [
            (0, 1),
            (1, 0),
            (1, 9),
            (1, 0x80),
            (1, 0x89),
            (6, 5),
            (6, 13),
            (6, 255),
            (7, b'x'),
            (7, 0xff),
            (19, 1),
        ] {
            let mut bad = good;
            bad[index] = value;
            assert!(Request::decode(&bad).is_none(), "byte {index} = {value}");
        }
    }

    #[test]
    fn random_requests_never_panic_or_yield_odd_pins() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let (pin, new_pin) = (pin("493817"), pin("580264"));
        let good = encoded(Request { op: Op::SetPin, uid: 1, admin: false, pin, new_pin });
        let mut accepted = 0;
        for _ in 0..200_000 {
            let mut data = good;
            for _ in 0..=random() % 4 {
                data[random() as usize % REQUEST_LEN] = random() as u8;
            }
            if let Some(req) = Request::decode(&data) {
                accepted += 1;
                for pin in [req.pin, req.new_pin].into_iter().flatten() {
                    assert!((6..=12).contains(&pin.as_bytes().len()));
                    assert!(pin.as_bytes().iter().all(u8::is_ascii_digit));
                }
            }
            let _ = Reply::decode([random() as u8, random() as u8]);
        }
        assert!(accepted > 1000, "the test must get past the header");
    }
}
