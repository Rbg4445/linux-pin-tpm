use crate::{Service, store::Store, turns::Turns};
use linux_pin_tpm_proto::{
    REQUEST_LEN, Reply, Request, Status, append_data, read_data, read_message,
};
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
/// Clients wait about this long, too.
const TURN_TIMEOUT: Duration = Duration::from_secs(5);
/// Keeps one user from using up all connections.
const MAX_CONNECTIONS_PER_USER: usize = 4;
/// For all users without a PIN together. With user namespaces, anyone can come
/// as thousands of different users. Those with a PIN do not depend on this:
/// only root can give someone the first PIN.
const MAX_CONNECTIONS_WITHOUT_PIN: usize = 16;
/// Root asks on behalf of everyone who runs sudo.
const MAX_CONNECTIONS_ROOT: usize = 32;
/// Stands for all users without a PIN. The kernel never uses this uid.
const WITHOUT_PIN: u32 = u32::MAX;

struct Shared {
    store: Store,
    turns: Turns,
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
        store: service.store(),
        turns: Turns::default(),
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
        let account = shared.account(uid);
        if !shared.admit(account) {
            continue;
        }
        let worker = shared.clone();
        let spawned = thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            let reply = worker.answer(&stream, uid);
            // Before replying: the client may come back at once, and must not
            // be refused because this connection still counts.
            worker.release(account);
            // Errors here are the client's: it left, stalled or sent garbage.
            if let Ok(reply) = reply {
                let _ = (&stream).write_all(&reply);
            }
        });
        if let Err(e) = spawned {
            eprintln!("cannot start a thread: {e}");
            shared.release(account);
        }
    }
    Ok(())
}

impl Shared {
    /// Who a connection counts for.
    fn account(&self, uid: u32) -> u32 {
        if uid == 0 || self.store.has_key(uid) { uid } else { WITHOUT_PIN }
    }

    fn admit(&self, account: u32) -> bool {
        let mut connections = self.connections.lock().unwrap();
        let own = connections.entry(account).or_default();
        let limit = match account {
            0 => MAX_CONNECTIONS_ROOT,
            WITHOUT_PIN => MAX_CONNECTIONS_WITHOUT_PIN,
            _ => MAX_CONNECTIONS_PER_USER,
        };
        let ok = *own < limit;
        *own += usize::from(ok);
        ok
    }

    fn release(&self, account: u32) {
        let mut connections = self.connections.lock().unwrap();
        if let Some(own) = connections.get_mut(&account) {
            *own -= 1;
            if *own == 0 {
                connections.remove(&account);
            }
        }
    }

    fn answer(&self, stream: &UnixStream, uid: u32) -> io::Result<Zeroizing<Vec<u8>>> {
        stream.set_write_timeout(Some(READ_TIMEOUT))?;
        let mut data = Zeroizing::new([0; REQUEST_LEN]);
        read_message(stream, &mut data[..], READ_TIMEOUT)?;
        Ok(match Request::decode(&data) {
            Some(req) => {
                let has_data = req.op.has_data();
                // May be a password, as may the reply.
                let data = Zeroizing::new(if has_data {
                    read_data(stream, READ_TIMEOUT)?
                } else {
                    Vec::new()
                });
                // Root mostly asks for the user who runs sudo.
                let who = if uid == 0 { req.uid } else { self.account(uid) };
                let _turn =
                    self.turns.wait(who, TURN_TIMEOUT).ok_or(io::ErrorKind::ResourceBusy)?;
                let mut service = self.service.lock().unwrap();
                *self.busy_since.lock().unwrap() = Some(Instant::now());
                let reply = if has_data {
                    let (reply, data) = service.handle_with_data(uid, &req, &data);
                    let reply = reply.encode();
                    // Large enough from the start: growing would leave a copy.
                    let mut message =
                        Zeroizing::new(Vec::with_capacity(reply.len() + 2 + data.len()));
                    message.extend_from_slice(&reply);
                    append_data(&mut message, &data);
                    message
                } else {
                    service.handle(uid, &req).encode().to_vec().into()
                };
                *self.busy_since.lock().unwrap() = None;
                reply
            }
            None => Reply { status: Status::Invalid, attempts_left: 0 }.encode().to_vec().into(),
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
