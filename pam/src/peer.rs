//! Who is at the other end of a socket?

use libc::{c_int, socklen_t, ucred};

/// The process that connected, as the kernel saw it then. `None` if this is not
/// a Unix socket.
///
/// systemd starts polkit's helper as root, with the connection of the program
/// that shows the password window as its standard input.
pub fn of(fd: c_int) -> Option<ucred> {
    let mut peer = ucred { pid: 0, uid: u32::MAX, gid: u32::MAX };
    let mut len = size_of::<ucred>() as socklen_t;
    let result = unsafe {
        libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut peer).cast(), &mut len)
    };
    // Without a peer the kernel answers with pid 0 and uid -1.
    (result == 0 && len as usize == size_of::<ucred>() && peer.pid > 0).then_some(peer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::File,
        net::{TcpListener, TcpStream},
        os::{fd::AsRawFd, unix::net::UnixStream},
    };

    #[test]
    fn names_the_other_end_of_a_unix_socket() {
        let (ours, _theirs) = UnixStream::pair().unwrap();
        let peer = of(ours.as_raw_fd()).unwrap();
        assert_eq!(peer.uid, unsafe { libc::getuid() });
        assert_eq!(peer.pid as u32, std::process::id());
    }

    #[test]
    fn knows_nobody_elsewhere() {
        assert!(of(File::open("/dev/null").unwrap().as_raw_fd()).is_none());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        assert!(of(stream.as_raw_fd()).is_none());
    }
}
