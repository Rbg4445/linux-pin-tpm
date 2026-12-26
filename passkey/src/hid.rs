//! CTAPHID: messages in 64-byte reports.

use rustix::rand::{GetRandomFlags, getrandom};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub const REPORT_LEN: usize = 64;
pub type Report = [u8; REPORT_LEN];

/// What `linux-pin-tpm-uhid` sends when no program has the security key open any
/// more, for example because the browser crashed. Channel 0 is never in use.
pub const ALL_GONE: Report = [0; REPORT_LEN];

const BROADCAST: u32 = 0xffff_ffff;
const MAX_MESSAGE: usize = 7609;
/// The oldest is forgotten when there are more.
const MAX_CHANNELS: usize = 1024;
const MESSAGE_TIMEOUT: Duration = Duration::from_millis(500);

const PING: u8 = 0x01;
const INIT: u8 = 0x06;
const CBOR: u8 = 0x10;
const CANCEL: u8 = 0x11;
const KEEPALIVE: u8 = 0x3b;
const ERROR: u8 = 0x3f;

const INVALID_COMMAND: u8 = 0x01;
const INVALID_LENGTH: u8 = 0x03;
const INVALID_SEQUENCE: u8 = 0x04;
const TIMEOUT: u8 = 0x05;
const CHANNEL_BUSY: u8 = 0x06;
const INVALID_CHANNEL: u8 = 0x0b;

/// Understands CBOR messages, but not those of U2F.
const CAPABILITIES: u8 = 0x04 | 0x08;

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    None,
    /// Answers that need no further thought.
    Send(Vec<Report>),
    Request {
        channel: u32,
        data: Vec<u8>,
    },
    /// The browser gave up on its request.
    Cancel(u32),
    /// Nobody is left to hear the answer.
    AllGone,
    /// The same, and it expects this answer.
    Restart(u32, Vec<Report>),
}

struct Partial {
    channel: u32,
    command: u8,
    len: usize,
    data: Vec<u8>,
    next: u8,
    since: Instant,
}

#[derive(Default)]
pub struct Hid {
    channels: VecDeque<u32>,
    partial: Option<Partial>,
}

impl Hid {
    pub fn receive(&mut self, report: &Report) -> Event {
        if *report == ALL_GONE {
            self.partial = None;
            return Event::AllGone;
        }
        let (channel, rest) = report.split_first_chunk().expect("a report is longer");
        let channel = u32::from_be_bytes(*channel);
        if rest[0] & 0x80 != 0 {
            self.first(channel, rest[0] & 0x7f, u16::from_be_bytes([rest[1], rest[2]]), &rest[3..])
        } else {
            self.next(channel, rest[0], &rest[1..])
        }
    }

    fn first(&mut self, channel: u32, command: u8, len: u16, data: &[u8]) -> Event {
        let len = usize::from(len);
        let known = self.channels.contains(&channel);
        if !known && !(channel == BROADCAST && command == INIT) {
            return error(channel, INVALID_CHANNEL);
        }
        if let Some(partial) = &self.partial {
            if partial.channel != channel && command != INIT {
                return error(channel, CHANNEL_BUSY);
            }
            if partial.channel == channel {
                self.partial = None;
                if command != INIT {
                    return error(channel, INVALID_SEQUENCE);
                }
            }
        }
        if len > MAX_MESSAGE || (command == INIT && len != 8) {
            return error(channel, INVALID_LENGTH);
        }
        if command == INIT {
            return self.init(channel, &data[..8]);
        }
        let data = data[..len.min(data.len())].to_vec();
        if data.len() == len {
            return complete(channel, command, data);
        }
        self.partial =
            Some(Partial { channel, command, len, data, next: 0, since: Instant::now() });
        Event::None
    }

    fn next(&mut self, channel: u32, number: u8, data: &[u8]) -> Event {
        // Stray ones are to be ignored.
        let Some(mut partial) = self.partial.take_if(|p| p.channel == channel) else {
            return Event::None;
        };
        if partial.next != number {
            return error(channel, INVALID_SEQUENCE);
        }
        partial.next += 1;
        let missing = partial.len - partial.data.len();
        partial.data.extend(&data[..missing.min(data.len())]);
        if partial.data.len() == partial.len {
            return complete(channel, partial.command, partial.data);
        }
        self.partial = Some(partial);
        Event::None
    }

    /// Random, so that other programs cannot cancel what the browser does.
    fn new_channel(&mut self) -> Option<u32> {
        let mut bytes = [0; 4];
        let new = loop {
            if getrandom(&mut bytes, GetRandomFlags::empty()) != Ok(bytes.len()) {
                return None;
            }
            let new = u32::from_ne_bytes(bytes);
            if new != 0 && new != BROADCAST && !self.channels.contains(&new) {
                break new;
            }
        };
        if self.channels.len() == MAX_CHANNELS {
            self.channels.pop_front();
        }
        self.channels.push_back(new);
        Some(new)
    }

    fn init(&mut self, channel: u32, nonce: &[u8]) -> Event {
        let assigned = if channel == BROADCAST {
            let Some(new) = self.new_channel() else {
                return error(channel, CHANNEL_BUSY);
            };
            new
        } else {
            channel
        };
        let mut data = nonce.to_vec();
        data.extend(assigned.to_be_bytes());
        // Protocol version, device version, capabilities.
        data.extend([2, 0, 1, 0, CAPABILITIES]);
        let answer = split(channel, INIT, &data);
        if channel == BROADCAST { Event::Send(answer) } else { Event::Restart(channel, answer) }
    }

    /// Call now and then: gives up on messages that stop halfway.
    pub fn tick(&mut self) -> Option<Vec<Report>> {
        let stalled = self.partial.take_if(|p| p.since.elapsed() > MESSAGE_TIMEOUT)?;
        Some(split(stalled.channel, ERROR, &[TIMEOUT]))
    }
}

fn complete(channel: u32, command: u8, data: Vec<u8>) -> Event {
    match command {
        CBOR if data.is_empty() => error(channel, INVALID_LENGTH),
        CBOR => Event::Request { channel, data },
        CANCEL => Event::Cancel(channel),
        PING => Event::Send(split(channel, PING, &data)),
        _ => error(channel, INVALID_COMMAND),
    }
}

fn error(channel: u32, code: u8) -> Event {
    Event::Send(split(channel, ERROR, &[code]))
}

pub fn busy(channel: u32) -> Vec<Report> {
    split(channel, ERROR, &[CHANNEL_BUSY])
}

pub fn answer(channel: u32, data: &[u8]) -> Vec<Report> {
    split(channel, CBOR, data)
}

/// "Still here, waiting for the user."
pub fn keepalive(channel: u32) -> Vec<Report> {
    split(channel, KEEPALIVE, &[2])
}

fn split(channel: u32, command: u8, data: &[u8]) -> Vec<Report> {
    let len = u16::try_from(data.len()).expect("messages are short").to_be_bytes();
    let first = data.len().min(REPORT_LEN - 7);
    let report = |head: &[u8], data: &[u8]| {
        let mut report = [0; REPORT_LEN];
        report[..4].copy_from_slice(&channel.to_be_bytes());
        report[4..4 + head.len()].copy_from_slice(head);
        report[4 + head.len()..][..data.len()].copy_from_slice(data);
        report
    };
    let mut reports = vec![report(&[0x80 | command, len[0], len[1]], &data[..first])];
    for (number, part) in data[first..].chunks(REPORT_LEN - 5).enumerate() {
        reports.push(report(&[number as u8], part));
    }
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(hid: &mut Hid) -> u32 {
        let Event::Send(answer) = hid.receive(&split(BROADCAST, INIT, b"12345678")[0]) else {
            panic!("no answer")
        };
        assert_eq!(&answer[0][7..15], b"12345678");
        u32::from_be_bytes(answer[0][15..19].try_into().unwrap())
    }

    #[test]
    fn long_messages_survive_splitting() {
        let mut hid = Hid::default();
        let channel = open(&mut hid);
        for len in [1, 57, 58, 116, 117, 1000, MAX_MESSAGE] {
            let data: Vec<u8> = (0..len).map(|n| n as u8).collect();
            let mut events: Vec<_> =
                split(channel, CBOR, &data).iter().map(|r| hid.receive(r)).collect();
            assert_eq!(events.pop().unwrap(), Event::Request { channel, data });
            assert!(events.iter().all(|e| *e == Event::None));
        }
    }

    #[test]
    fn other_channels_wait_and_bad_ones_are_refused() {
        let mut hid = Hid::default();
        let (a, b) = (open(&mut hid), open(&mut hid));
        assert_ne!(a, b);
        assert_ne!(a.wrapping_add(1), b);
        assert_eq!(hid.receive(&split(77, CBOR, b"x")[0]), error(77, INVALID_CHANNEL));
        assert_eq!(hid.receive(&split(0, CBOR, b"x")[0]), error(0, INVALID_CHANNEL));
        let long = split(a, CBOR, &[1; 100]);
        assert_eq!(hid.receive(&long[0]), Event::None);
        assert_eq!(hid.receive(&split(b, CBOR, b"x")[0]), error(b, CHANNEL_BUSY));
        assert!(matches!(hid.receive(&long[1]), Event::Request { .. }));
        // Everyone left in the middle of a message.
        assert_eq!(hid.receive(&long[0]), Event::None);
        assert_eq!(hid.receive(&ALL_GONE), Event::AllGone);
        assert_eq!(hid.receive(&long[1]), Event::None);
        // Out of order.
        assert_eq!(hid.receive(&long[0]), Event::None);
        let mut skipped = long[1];
        skipped[4] = 1;
        assert_eq!(hid.receive(&skipped), error(a, INVALID_SEQUENCE));
        assert_eq!(hid.receive(&long[1]), Event::None);
    }

    #[test]
    fn random_reports_never_panic() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut hid = Hid::default();
        let channel = open(&mut hid);
        let mut requests = 0;
        for _ in 0..300_000 {
            let mut report: Report = std::array::from_fn(|_| random() as u8);
            report[..4].copy_from_slice(&channel.to_be_bytes());
            report[4] = [0x90, 0x90, 0x86, 0x81, 0, 1, 2, random() as u8][random() as usize % 8];
            report[5] = 0;
            requests += usize::from(matches!(hid.receive(&report), Event::Request { .. }));
        }
        assert!(requests > 1000);
    }
}
