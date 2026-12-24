use crate::{Error, Result};
use std::fmt;
use tss_esapi::structures::Auth;
use zeroize::Zeroizing;

/// A PIN that is wiped from memory when dropped.
pub struct Pin(Zeroizing<String>);

impl Pin {
    /// Takes ownership so the caller's copy is wiped too, even when invalid.
    pub fn new(raw: String) -> Result<Self> {
        let raw = Zeroizing::new(raw);
        if (6..=12).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Pin(raw))
        } else {
            Err(Error::InvalidPin)
        }
    }

    pub(crate) fn to_auth(&self) -> Result<Auth> {
        // `Auth` zeroizes its own buffer on drop.
        Ok(Auth::try_from(self.0.as_bytes())?)
    }
}

impl fmt::Debug for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pin(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_6_to_12_ascii_digits() {
        for ok in ["000000", "123456", "123456789012"] {
            assert!(Pin::new(ok.into()).is_ok(), "{ok}");
        }
        for bad in ["", "12345", "1234567890123", "12345a", "12345 ", "١٢٣٤٥٦", "12345\0"] {
            assert!(matches!(Pin::new(bad.into()), Err(Error::InvalidPin)), "{bad:?}");
        }
    }

    #[test]
    fn debug_does_not_leak() {
        let shown = format!("{:?}", Pin::new("123456".into()).unwrap());
        assert!(!shown.contains("123456"));
    }
}
