use crate::{REPLY_LEN, REQUEST_LEN, Reply, Request, append_data, read_data, read_message};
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
    let mut data = Zeroizing::new([0; REQUEST_LEN]);
    req.encode(&mut data);
    exchange(socket, &data[..], timeout).map(|(reply, ..)| reply)
}

/// The same for requests about passkeys, which carry data both ways.
pub fn call_with_data(
    socket: &Path,
    req: &Request,
    data: &[u8],
    timeout: Duration,
) -> io::Result<(Reply, Vec<u8>)> {
    let mut head = Zeroizing::new([0; REQUEST_LEN]);
    req.encode(&mut head);
    // Large enough from the start: growing would leave a copy of the PIN.
    let mut message = Zeroizing::new(Vec::with_capacity(REQUEST_LEN + 2 + data.len()));
    message.extend_from_slice(&head[..]);
    append_data(&mut message, data);
    let (reply, stream, left) = exchange(socket, &message, timeout)?;
    Ok((reply, read_data(&stream, left)?))
}

fn exchange(
    socket: &Path,
    message: &[u8],
    timeout: Duration,
) -> io::Result<(Reply, UnixStream, Duration)> {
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
    if send(&fd, message, SendFlags::NOSIGNAL)? != message.len() {
        return Err(io::ErrorKind::WriteZero.into());
    }
    let stream = UnixStream::from(fd);
    stream.set_nonblocking(false)?;
    let mut reply = [0; REPLY_LEN];
    read_message(&stream, &mut reply, deadline.saturating_duration_since(Instant::now()))?;
    let reply = Reply::decode(reply).ok_or(io::ErrorKind::InvalidData)?;
    Ok((reply, stream, deadline.saturating_duration_since(Instant::now())))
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
        let req = Request { op: Op::Status, uid: 1, admin: false, pin: None, new_pin: None };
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
