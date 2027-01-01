//! Creates the virtual security key, which takes root, and passes its reports
//! on to the user's `linux-pin-tpm-passkey`.
//!
//! Whoever can open `/dev/uhid` can also create a keyboard and type. So that
//! file never leaves this program: users get a security key and nothing else.
//!
//! The system hands every security key to whoever sits at the screen, no matter
//! who asked for it. So only that person may ask, or others could slip theirs
//! into that person's browser. For the same reason the key goes away when its
//! owner does, which also cuts off everyone who still has it open.

#[path = "../../../pam/src/session.rs"]
mod session;

use linux_pin_tpm_passkey::{
    DEVICE_SOCKET,
    hid::{ALL_GONE, REPORT_LEN},
};
use linux_pin_tpm_proto::{Op, Request, Status, client};
use rustix::event::{PollFd, PollFlags, poll};
use std::{
    collections::HashSet,
    ffi::{c_char, c_int, c_void},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::fd::BorrowedFd,
    os::unix::{
        fs::{FileTypeExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    process::ExitCode,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// From linux/uhid.h. Numbers are in the byte order of the machine.
const DESTROY: u32 = 1;
const CLOSE: u32 = 5;
const OUTPUT: u32 = 6;
const GET_REPORT: u32 = 9;
const GET_REPORT_REPLY: u32 = 10;
const CREATE2: u32 = 11;
const INPUT2: u32 = 12;
const SET_REPORT: u32 = 13;
const SET_REPORT_REPLY: u32 = 14;
const EVENT_LEN: usize = 4380;
const MAX_DATA: usize = 4096;
/// Not true, but OpenSSH's library looks at no other keys.
const BUS_USB: u16 = 3;
const EIO: u16 = 5;
const NONBLOCK: i32 = rustix::fs::OFlags::NONBLOCK.bits() as i32;

/// A FIDO device with reports of 64 bytes in both directions.
const DESCRIPTOR: &[u8] = &[
    0x06, 0xd0, 0xf1, 0x09, 0x01, 0xa1, 0x01, 0x09, 0x20, 0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08,
    0x95, 0x40, 0x81, 0x02, 0x09, 0x21, 0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08, 0x95, 0x40, 0x91,
    0x02, 0xc0,
];

const MAX_DEVICES: usize = 16;
/// More than the longest message there is.
const MAX_BACKLOG: usize = 256 * REPORT_LEN;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let socket = match (args.next().as_deref(), args.next()) {
        (None, _) => DEVICE_SOCKET.to_owned(),
        (Some("--socket"), Some(path)) => path,
        _ => {
            eprintln!("usage: linux-pin-tpm-uhid [--socket PATH]");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = serve(&socket) {
        eprintln!("error: {socket}: {e}");
    }
    ExitCode::FAILURE
}

fn serve(socket: &str) -> io::Result<()> {
    if fs::symlink_metadata(socket).is_ok_and(|m| m.file_type().is_socket()) {
        fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o666))?;
    let users = Arc::new(Mutex::new(HashSet::new()));
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(e) => {
                eprintln!("accept failed: {e}");
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        let Ok(peer) = rustix::net::sockopt::socket_peercred(&stream) else {
            continue;
        };
        let uid = peer.uid.as_raw();
        if !at_the_screen(uid) {
            continue;
        }
        {
            // One each.
            let mut users = users.lock().unwrap();
            if users.len() >= MAX_DEVICES || !users.insert(uid) {
                continue;
            }
        }
        let users = users.clone();
        thread::spawn(move || {
            if !has_pin(uid) {
                eprintln!("no security key for uid {uid}, who has no PIN");
            } else if let Err(e) = forward(stream, uid) {
                eprintln!("security key of uid {uid}: {e}");
            }
            users.lock().unwrap().remove(&uid);
        });
    }
    Ok(())
}

fn has_pin(uid: u32) -> bool {
    let req = Request { op: Op::Status, uid, admin: false, pin: None, new_pin: None };
    client::call(client::DEFAULT_SOCKET.as_ref(), &req, Duration::from_secs(5))
        .is_ok_and(|reply| matches!(reply.status, Status::Ok | Status::Blocked))
}

/// The virtual device belongs to the first seat, like everything without one.
fn at_the_screen(uid: u32) -> bool {
    session::is_local(uid, Some(c"seat0"))
}

unsafe extern "C" {
    fn sd_login_monitor_new(category: *const c_char, monitor: *mut *mut c_void) -> c_int;
    fn sd_login_monitor_get_fd(monitor: *mut c_void) -> c_int;
    fn sd_login_monitor_flush(monitor: *mut c_void) -> c_int;
    fn sd_login_monitor_unref(monitor: *mut c_void) -> *mut c_void;
}

/// Hears from logind when someone logs in or out, or switches users.
struct Logins(*mut c_void);

impl Logins {
    fn watch() -> io::Result<Self> {
        let mut monitor = null_mut();
        let result = unsafe { sd_login_monitor_new(null(), &mut monitor) };
        if result < 0 { Err(io::Error::from_raw_os_error(-result)) } else { Ok(Logins(monitor)) }
    }

    fn fd(&self) -> BorrowedFd<'_> {
        unsafe { BorrowedFd::borrow_raw(sd_login_monitor_get_fd(self.0)) }
    }

    fn flush(&self) {
        unsafe { sd_login_monitor_flush(self.0) };
    }
}

impl Drop for Logins {
    fn drop(&mut self) {
        unsafe { sd_login_monitor_unref(self.0) };
    }
}

/// Until the user's program goes away, or the user does. Closing the file removes the device.
fn forward(mut user: UnixStream, uid: u32) -> io::Result<()> {
    // First watch, then look, so that nothing in between is missed.
    let logins = Logins::watch()?;
    if !at_the_screen(uid) {
        return Ok(());
    }
    let mut device =
        OpenOptions::new().read(true).write(true).custom_flags(NONBLOCK).open("/dev/uhid")?;
    device.write_all(&create_event())?;
    // A program that stops reading must not keep us waiting.
    user.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut event = vec![0; EVENT_LEN];
    let mut reports = Vec::with_capacity(MAX_BACKLOG);
    loop {
        let (from_user, from_device, from_logins) = {
            let mut fds = [
                PollFd::new(&user, PollFlags::IN),
                PollFd::new(&device, PollFlags::IN),
                PollFd::from_borrowed_fd(logins.fd(), PollFlags::IN),
            ];
            match poll(&mut fds, None) {
                Err(rustix::io::Errno::INTR) => continue,
                result => result?,
            };
            let [user, device, logins] = fds.map(|fd| !fd.revents().is_empty());
            (user, device, logins)
        };
        if from_logins {
            logins.flush();
            if !at_the_screen(uid) {
                return device.write_all(&DESTROY.to_ne_bytes());
            }
        }
        if from_device {
            // The kernel holds 32 events and drops the rest, but a browser may
            // write faster than we pass it on. So fetch everything before passing it on.
            reports.clear();
            while reports.len() < MAX_BACKLOG {
                event.fill(0);
                match device.read(&mut event) {
                    Ok(_) => handle_event(&event, &mut device, &mut reports)?,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e),
                }
            }
            user.write_all(&reports)?;
        }
        if from_user {
            let mut report = [0; REPORT_LEN];
            // In one piece or almost, since the sender writes whole reports.
            user.set_read_timeout(Some(Duration::from_secs(2)))?;
            match user.read_exact(&mut report) {
                Ok(()) => device.write_all(&input_event(&report))?,
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return device.write_all(&DESTROY.to_ne_bytes());
                }
                Err(e) => return Err(e),
            }
        }
    }
}

fn handle_event(event: &[u8], device: &mut File, reports: &mut Vec<u8>) -> io::Result<()> {
    let (kind, body) = event.split_first_chunk().expect("events are longer");
    match u32::from_ne_bytes(*kind) {
        OUTPUT => {
            let len = usize::from(u16::from_ne_bytes([body[MAX_DATA], body[MAX_DATA + 1]]));
            // The number of the report comes first. We have only one, number 0.
            if len == REPORT_LEN + 1 && body[0] == 0 {
                reports.extend(&body[1..len]);
            }
            Ok(())
        }
        CLOSE => {
            reports.extend(ALL_GONE);
            Ok(())
        }
        // Not part of the protocol, but whoever asks waits for an answer.
        GET_REPORT => device.write_all(&refusal(GET_REPORT_REPLY, &body[..4], 4)),
        SET_REPORT => device.write_all(&refusal(SET_REPORT_REPLY, &body[..4], 2)),
        _ => Ok(()),
    }
}

fn refusal(kind: u32, id: &[u8], len: usize) -> Vec<u8> {
    let mut event = kind.to_ne_bytes().to_vec();
    event.extend(id);
    event.extend(EIO.to_ne_bytes());
    event.resize(8 + len, 0);
    event
}

fn create_event() -> Vec<u8> {
    let mut event = CREATE2.to_ne_bytes().to_vec();
    let mut text = |text: &str, len: usize| {
        let end = event.len() + len;
        event.extend(text.as_bytes());
        event.resize(end, 0);
    };
    text("linux-pin-tpm passkeys", 128);
    text("linux-pin-tpm", 64);
    // Everyone can read this, so it does not say whose key it is.
    text("", 64);
    event.extend((DESCRIPTOR.len() as u16).to_ne_bytes());
    event.extend(BUS_USB.to_ne_bytes());
    event.extend([0; 16]); // vendor, product, version, country
    event.extend(DESCRIPTOR);
    event
}

fn input_event(report: &[u8; REPORT_LEN]) -> Vec<u8> {
    let mut event = INPUT2.to_ne_bytes().to_vec();
    event.extend((REPORT_LEN as u16).to_ne_bytes());
    event.extend(report);
    event
}
