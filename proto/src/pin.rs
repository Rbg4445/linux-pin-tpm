use std::fmt;
use zeroize::Zeroizing;

/// A PIN that is wiped from memory when dropped.
#[derive(Clone)]
pub struct Pin(Zeroizing<String>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPin;

impl fmt::Display for InvalidPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PIN must be 6 to 12 digits")
    }
}

impl std::error::Error for InvalidPin {}

impl Pin {
    /// Takes ownership so the caller's copy is wiped too, even when invalid.
    pub fn new(raw: String) -> Result<Self, InvalidPin> {
        let raw = Zeroizing::new(raw);
        if (6..=12).contains(&raw.len()) && raw.bytes().all(|b| b.is_ascii_digit()) {
            Ok(Pin(raw))
        } else {
            Err(InvalidPin)
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// For comparing two entries by the same user, not for authentication.
    pub fn matches(&self, other: &Pin) -> bool {
        *self.0 == *other.0
    }

    /// Whether this is among the first guesses anyone would make. An attacker
    /// gets a handful of attempts, so only these really matter.
    pub fn is_weak(&self) -> bool {
        const COMMON: [&str; 22] = [
            "123321",
            "112233",
            "332211",
            "159753",
            "147258",
            "258369",
            "789456",
            "123654",
            "142536",
            "102030",
            "010203",
            "123789",
            "159357",
            "135790",
            "246810",
            "123123123",
            "147258369",
            "789456123",
            "11223344",
            "12344321",
            "1231231",
            "1234512345",
        ];
        let d = self.as_bytes();
        let step = (d[1] + 10 - d[0]) % 10;
        let sequence =
            [1, 9].contains(&step) && d.windows(2).all(|w| (w[1] + 10 - w[0]) % 10 == step);
        let repeats = (1..=4).any(|n| d.iter().zip(&d[n..]).all(|(a, b)| a == b));
        let distinct = (b'0'..=b'9').filter(|digit| d.contains(digit)).count();
        sequence
            || (repeats && d.len() % 2 == 0)
            || distinct <= 2
            || COMMON.contains(&&**self.0)
            || self.is_date()
    }
}

impl Pin {
    /// Birthdays are the first thing to try for someone who knows the user.
    fn is_date(&self) -> bool {
        let number = |from: usize, len: usize| {
            self.as_bytes()[from..][..len].iter().fold(0, |n, d| n * 10 + u32::from(d - b'0'))
        };
        let day_and_month = |from: usize| {
            let (a, b) = (number(from, 2), number(from + 2, 2));
            let fits = |day, month| (1..=31).contains(&day) && (1..=12).contains(&month);
            fits(a, b) || fits(b, a)
        };
        let year = |from| (1900..2100).contains(&number(from, 4));
        match self.0.len() {
            6 => day_and_month(0) || day_and_month(2),
            8 => (day_and_month(0) && year(4)) || (year(0) && day_and_month(4)),
            _ => false,
        }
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
            assert!(Pin::new(bad.into()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn debug_does_not_leak() {
        let shown = format!("{:?}", Pin::new("123456".into()).unwrap());
        assert!(!shown.contains("123456"));
    }

    #[test]
    fn weak_pins_are_recognized() {
        let weak = |s: &str| Pin::new(s.into()).unwrap().is_weak();
        for pin in [
            "000000",
            "123456",
            "654321",
            "7890123",
            "098765",
            "121212",
            "123123",
            "12341234",
            "111222",
            "112233",
            "1234567890",
            "100000",
            "159753",
            "170895",
            "083195",
            "950817",
            "17081995",
            "20010917",
        ] {
            assert!(weak(pin), "{pin}");
        }
        for pin in ["493817", "580264", "716093", "8301746", "204981736650"] {
            assert!(!weak(pin), "{pin}");
        }
    }
}
