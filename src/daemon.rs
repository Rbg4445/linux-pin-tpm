use crate::Service;
use linux_pin_tpm_proto::{REQUEST_LEN, Reply, Request, Status, read_message};
use std::{
    collections::HashMap,
    fs, io,
    io::Write,
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// Clients give up long before this; it only has to be clear that the TPM (or
/// the disk) hangs rather than being slow.
pub const STUCK_AFTER: Duration = Duration::from_secs(30);
const MAX_CONNECTIONS: usize = 64;
/// Keeps one user from using up all connections.
const MAX_CONNECTIONS_PER_USER: usize = 4;
/// Root asks on behalf of everyone who runs sudo. Comes on top of the total.
const MAX_CONNECTIONS_ROOT: usize = 32;

struct Shared {
    service: Mutex<Service>,
    busy_since: Mutex<Option<Instant>>,
    connections: Mutex<HashMap<u32, usize>>,
}

/// Exits the process if one request takes longer than `stuck_after`, so that
/// systemd can restart it.
pub fn serve(service: Service, socket: &Path, stuck_after: Duration) -> io::Result<()> {
    if fs::symlink_metadata(socket).is_ok_and(|m| m.file_type().is_socket()) {
        fs::remove_file(socket)?;
    }
    // Half-updated state must not be used, so no thread may outlive a panic.
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        std::process::abort();
    }));
    let listener = UnixListener::bind(socket)?;
    // Everyone may connect; `Service` decides by the caller's uid.
    fs::set_permissions(socket, fs::Permissions::from_mode(0o666))?;

    let shared = Arc::new(Shared {
        service: Mutex::new(service),
        busy_since: Mutex::new(None),
        connections: Mutex::new(HashMap::new()),
    });
    let watched = shared.clone();
    thread::spawn(move || watchdog(&watched, stuck_after));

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
        if !shared.admit(uid) {
            continue;
        }
        let worker = shared.clone();
        let spawned = thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            let reply = worker.answer(&stream, uid);
            // Before replying: the client may come back at once, and must not
            // be refused because this connection still counts.
            worker.release(uid);
            // Errors here are the client's: it left, stalled or sent garbage.
            if let Ok(reply) = reply {
                let _ = (&stream).write_all(&reply.encode());
            }
        });
        if let Err(e) = spawned {
            eprintln!("cannot start a thread: {e}");
            shared.release(uid);
        }
    }
    Ok(())
}

impl Shared {
    fn admit(&self, uid: u32) -> bool {
        let mut connections = self.connections.lock().unwrap();
        let total: usize = connections.iter().filter(|(u, _)| **u != 0).map(|(_, n)| n).sum();
        let own = connections.entry(uid).or_default();
        let ok = match uid {
            0 => *own < MAX_CONNECTIONS_ROOT,
            _ => *own < MAX_CONNECTIONS_PER_USER && total < MAX_CONNECTIONS,
        };
        if ok {
            *own += 1;
        } else if *own == 0 {
            connections.remove(&uid);
        }
        ok
    }

    fn release(&self, uid: u32) {
        let mut connections = self.connections.lock().unwrap();
        if let Some(own) = connections.get_mut(&uid) {
            *own -= 1;
            if *own == 0 {
                connections.remove(&uid);
            }
        }
    }

    fn answer(&self, stream: &UnixStream, uid: u32) -> io::Result<Reply> {
        stream.set_write_timeout(Some(READ_TIMEOUT))?;
        let mut data = Zeroizing::new([0; REQUEST_LEN]);
        read_message(stream, &mut data[..], READ_TIMEOUT)?;
        Ok(match Request::decode(&data) {
            Some(req) => {
                let mut service = self.service.lock().unwrap();
                *self.busy_since.lock().unwrap() = Some(Instant::now());
                let reply = service.handle(uid, &req);
                *self.busy_since.lock().unwrap() = None;
                reply
            }
            None => Reply { status: Status::Invalid, attempts_left: 0 },
        })
    }
}

fn watchdog(shared: &Shared, stuck_after: Duration) {
    loop {
        thread::sleep(Duration::from_millis(500));
        let busy_since = *shared.busy_since.lock().unwrap();
        if busy_since.is_some_and(|t| t.elapsed() > stuck_after) {
            eprintln!("a request is stuck, exiting");
            std::process::exit(1);
        }
    }
}
