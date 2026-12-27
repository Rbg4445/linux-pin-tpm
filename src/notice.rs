//! Wrong PINs that the user should hear about: those that the right PIN did not
//! follow soon. Typing it wrong oneself is not worth a message.

/// How soon the right PIN has to come.
pub(crate) const SOON_SECS: u64 = 60;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WrongPins {
    /// Not followed by the right PIN.
    settled: u32,
    /// The latest ones, about which that is not clear yet.
    recent: u32,
    last: u64,
}

impl WrongPins {
    fn settle(&mut self, now: u64) {
        if now.saturating_sub(self.last) >= SOON_SECS {
            self.settled = self.settled.saturating_add(self.recent);
            self.recent = 0;
        }
    }

    pub fn wrong(&mut self, now: u64) {
        self.settle(now);
        self.recent = self.recent.saturating_add(1);
        self.last = now;
    }

    pub fn right(&mut self, now: u64) {
        self.settle(now);
        self.recent = 0;
    }

    /// Those to tell the user about, once.
    pub fn take(&mut self, now: u64) -> u8 {
        self.settle(now);
        std::mem::take(&mut self.settled).try_into().unwrap_or(u8::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.settled == 0 && self.recent == 0
    }

    pub fn to_bytes(self) -> [u8; 16] {
        let mut data = [0; 16];
        data[..4].copy_from_slice(&self.settled.to_be_bytes());
        data[4..8].copy_from_slice(&self.recent.to_be_bytes());
        data[8..].copy_from_slice(&self.last.to_be_bytes());
        data
    }

    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let data: &[u8; 16] = data.try_into().ok()?;
        Some(WrongPins {
            settled: u32::from_be_bytes(data[..4].try_into().ok()?),
            recent: u32::from_be_bytes(data[4..8].try_into().ok()?),
            last: u64::from_be_bytes(data[8..].try_into().ok()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_typing_errors_are_not_reported() {
        let mut w = WrongPins::default();
        w.wrong(1000);
        w.wrong(1010);
        assert_eq!(w.take(1020), 0, "too early to tell");
        w.right(1030);
        assert!(w.is_empty());
        assert_eq!(w.take(5000), 0);
    }

    #[test]
    fn others_are_reported_once() {
        let mut w = WrongPins::default();
        w.wrong(1000);
        w.wrong(1010);
        w.right(1000 + 3600);
        assert_eq!((w.take(9000), w.take(9000)), (2, 0));
    }

    #[test]
    fn an_own_error_does_not_hide_earlier_ones() {
        let mut w = WrongPins::default();
        w.wrong(1000);
        w.wrong(5000);
        w.right(5010);
        assert_eq!(w.take(5011), 1);
    }

    #[test]
    fn stored_and_read_again() {
        let mut w = WrongPins::default();
        w.wrong(1000);
        w.wrong(5000);
        assert_eq!(WrongPins::from_bytes(&w.to_bytes()), Some(w));
        assert_eq!(WrongPins::from_bytes(b"short"), None);
    }
}
