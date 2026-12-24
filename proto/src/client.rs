use crate::{REPLY_LEN, REQUEST_LEN, Reply, Request, read_message};
use rustix::net::{
    AddressFamily, SendFlags, SocketAddrUnix, SocketFlags, SocketType, connect, send, socket_with,
};
use std::{
    io,
    os::unix::net::UnixStream,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub const DEFAULT_SOCKET: &str = "/run/linux-pin-tpm/socket";

/// Asks the daemon. Gives up after `timeout` if it does not answer, so callers
/// can fall back to the password.
///
/// Runs inside sudo and the lock screen: it must neither block nor raise a
/// signal, whatever state the daemon is in.
pub fn call(socket: &Path, req: &Request, timeout: Duration) -> io::Result<Reply> {
    // A blocking connect waits without limit while the daemon's queue is full.
    let fd = socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    let deadline = Instant::now() + timeout;
    // The queue is also full for a moment when someone floods the daemon.
    while let Err(e) = connect(&fd, &SocketAddrUnix::new(socket)?) {
        if e != rustix::io::Errno::AGAIN || Instant::now() >= deadline {
            return Err(e.into());
        }
        sleep(Duration::from_millis(10));
    }
    // The request fits any socket buffer, so this does not wait. Without
    // NOSIGNAL, a daemon that just went away would kill us with SIGPIPE.
    let mut data = Zeroizing::new([0; REQUEST_LEN]);
    req.encode(&mut data);
    if send(&fd, &data[..], SendFlags::NOSIGNAL)? != data.len() {
        return Err(io::ErrorKind::WriteZero.into());
    }
    let stream = UnixStream::from(fd);
    stream.set_nonblocking(false)?;
    let mut reply = [0; REPLY_LEN];
    read_message(&stream, &mut reply, deadline.saturating_duration_since(Instant::now()))?;
    Reply::decode(reply).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Op, Request};
    use std::os::unix::net::UnixListener;

    #[test]
    fn frozen_daemon_with_a_full_queue_does_not_block() {
        let path = std::env::temp_dir().join(format!("lpt-queue-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap(); // never accepts
        rustix::net::listen(&listener, 1).unwrap(); // a short queue
        let req = Request { op: Op::Status, uid: 1, pin: None, new_pin: None };
        let begin = Instant::now();
        let mut open = Vec::new();
        let full = (0..50).any(|_| {
            let fd = socket_with(
                AddressFamily::UNIX,
                SocketType::STREAM,
                SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
                None,
            )
            .unwrap();
            let refused = connect(&fd, &SocketAddrUnix::new(&path).unwrap()).is_err();
            open.push(fd);
            refused
        });
        assert!(full, "could not fill the queue");
        assert!(call(&path, &req, Duration::from_millis(200)).is_err());
        assert!(begin.elapsed() < Duration::from_secs(5));
        std::fs::remove_file(&path).unwrap();
    }
}
