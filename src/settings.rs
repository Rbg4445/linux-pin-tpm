//! `linux-pin-tpm settings`: the window that shows the state of the PIN and
//! changes it, and turns its uses on and off; as `welcome`, a guide to the first
//! PIN. The window is a program of its own, spoken to in lines of text.

use crate::{Op, Pin, Reply, Request, Status, client};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::{
        fd::OwnedFd,
        unix::{fs::MetadataExt, net::UnixStream},
    },
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};
use zeroize::Zeroizing;

enum Wish {
    Change(Pin, Pin),
    First(Pin),
    /// Ask for the PIN in this place, or no longer.
    Use(&'static str, bool),
}

/// Where the PIN can be used, as `setup.sh enable` calls it.
const PLACES: [&str; 5] = ["kde", "gnome", "sudo", "admin", "passkey"];

pub struct Settings<'a> {
    /// This program.
    pub own: &'a Path,
    /// The one that shows the window.
    pub window: &'a Path,
    /// The installed copy of setup.sh. Belongs to root, as it runs as root.
    pub setup: &'a Path,
    /// Runs a program as root after asking for the password.
    pub pkexec: &'a Path,
    pub socket: &'a Path,
    pub uid: u32,
    /// Explain everything first.
    pub guide: bool,
}

impl Settings<'_> {
    /// Runs until the window is closed.
    pub fn run(&self) -> io::Result<()> {
        // Sockets, not pipes: other programs of the user could open the window's
        // pipes through /proc before it has protected itself.
        let (mut input, stdin) = UnixStream::pair()?;
        let (output, stdout) = UnixStream::pair()?;
        let mut child = Command::new(self.window)
            .arg("--settings")
            .stdin(OwnedFd::from(stdin))
            .stdout(OwnedFd::from(stdout))
            .spawn()?;
        let mut output = BufReader::with_capacity(64, output);
        input.write_all(self.state().as_bytes())?;
        loop {
            // Large enough from the start: growing would leave a copy of the PIN.
            let mut line = Zeroizing::new(String::with_capacity(64));
            if !output.read_line(&mut line).is_ok_and(|n| n > 0) {
                break;
            }
            let Some(wish) = parse(&line) else {
                break;
            };
            let (result, left) = self.fulfil(wish);
            let answer = format!("{{\"result\":\"{result}\",\"left\":{left}}}\n");
            if input.write_all((self.state() + &answer).as_bytes()).is_err() {
                break;
            }
        }
        drop(input);
        child.wait().map(|_| ())
    }
}

fn parse(line: &str) -> Option<Wish> {
    let mut words = line.trim_end().split(' ');
    let kind = words.next()?;
    let mut pin = || Pin::new(words.next()?.to_owned()).ok();
    let wish = match kind {
        "change" => Wish::Change(pin()?, pin()?),
        "first" => Wish::First(pin()?),
        "on" | "off" => {
            let place = words.next()?;
            Wish::Use(PLACES.into_iter().find(|p| *p == place)?, kind == "on")
        }
        _ => return None,
    };
    words.next().is_none().then_some(wish)
}

impl Settings<'_> {
    fn ask(&self, op: Op, pin: Option<Pin>, new_pin: Option<Pin>) -> Option<Reply> {
        let req = Request { op, uid: self.uid, pin, new_pin };
        // Setting a PIN waits for the disk.
        let seconds = if op == Op::SetPin { 30 } else { 5 };
        client::call(self.socket, &req, Duration::from_secs(seconds)).ok()
    }

    fn fulfil(&self, wish: Wish) -> (&'static str, u8) {
        match wish {
            Wish::Change(old, new) => match self.ask(Op::SetPin, Some(old), Some(new)) {
                Some(reply) => (name(reply.status), reply.attempts_left),
                None => ("failed", 0),
            },
            // Root could also replace a PIN, but that would make the passkeys useless.
            Wish::First(new) => match self.ask(Op::Status, None, None) {
                Some(Reply { status: Status::NotEnrolled, .. }) => (self.first(&new), 0),
                _ => ("failed", 0),
            },
            Wish::Use(place, on) => (self.switch(place, on), 0),
        }
    }
}

fn name(status: Status) -> &'static str {
    match status {
        Status::Ok => "ok",
        Status::WrongPin => "wrong",
        Status::WeakPin => "weak",
        Status::Blocked | Status::TpmLocked => "blocked",
        Status::WrongTpm => "tpm",
        _ => "failed",
    }
}

impl Settings<'_> {
    /// The first PIN needs root, and so the password: polkit asks for it.
    fn first(&self, pin: &Pin) -> &'static str {
        if pin.is_weak() {
            return "weak";
        }
        let set = || -> io::Result<Option<i32>> {
            let (mut ours, stdin) = UnixStream::pair()?;
            let mut child = Command::new(self.pkexec)
                .arg(self.own)
                .args(["set-pin", "--stdin", "--uid", &self.uid.to_string()])
                .stdin(OwnedFd::from(stdin))
                .stdout(Stdio::null())
                .spawn()?;
            let mut line = Zeroizing::new(Vec::with_capacity(16));
            line.extend_from_slice(pin.as_bytes());
            line.push(b'\n');
            // Fails if it was refused at once; the exit code tells.
            let _ = ours.write_all(&line);
            Ok(child.wait()?.code())
        };
        match set() {
            Ok(Some(0)) => "ok",
            // pkexec's own: the user closed its window.
            Ok(Some(126)) => "cancelled",
            _ => "failed",
        }
    }

    fn switch(&self, place: &str, on: bool) -> &'static str {
        let done = Command::new(self.pkexec)
            .arg(self.setup)
            .args([if on { "enable" } else { "disable" }, place])
            .stdin(Stdio::null())
            // What it says would go into the window's words.
            .stdout(Stdio::null())
            .status();
        match done.map(|status| status.code()) {
            Ok(Some(0)) => {
                // The service that was just started needs a moment to show up.
                for _ in 0..20 {
                    if in_use(place) == on {
                        break;
                    }
                    sleep(Duration::from_millis(100));
                }
                if in_use(place) == on { "ok" } else { "refused" }
            }
            Ok(Some(126)) => "cancelled",
            _ => "refused",
        }
    }

    /// One line of JSON. Only our own words go in, so nothing needs escaping.
    fn state(&self) -> String {
        let (uid, guide) = (self.uid, self.guide);
        let (pin, left) = match self.ask(Op::Status, None, None) {
            Some(Reply { status: Status::Ok, attempts_left }) => ("set", attempts_left),
            Some(Reply { status: Status::Blocked, .. }) => ("blocked", 0),
            Some(Reply { status: Status::NotEnrolled, .. }) => ("none", 0),
            _ => ("unknown", 0),
        };
        let uses: Vec<String> =
            PLACES.into_iter().filter(|p| in_use(p)).map(|p| format!("\"{p}\"")).collect();
        let uses = uses.join(",");
        let switches = belongs_to_root(self.setup);
        let gnome = is_gnome(&env::var("XDG_CURRENT_DESKTOP").unwrap_or_default());
        format!(
            "{{\"state\":{{\"pin\":\"{pin}\",\"left\":{left},\"uid\":{uid},\"uses\":[{uses}],\"switches\":{switches},\"gnome\":{gnome},\"guide\":{guide}}}}}\n"
        )
    }
}

/// Which lock screen to speak of. Ubuntu says "ubuntu:GNOME".
fn is_gnome(desktop: &str) -> bool {
    desktop.split(':').any(|name| name == "GNOME")
}

/// So that nobody else can change what will run as root.
fn belongs_to_root(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0)
}

fn in_use(place: &str) -> bool {
    let file = match place {
        "passkey" => return Path::new("/run/linux-pin-tpm-uhid/socket").exists(),
        "admin" => "polkit-1",
        "gnome" => "gdm-password",
        other => other,
    };
    fs::read_to_string(Path::new("/etc/pam.d").join(file)).is_ok_and(|text| offers_pin(&text))
}

fn offers_pin(pam: &str) -> bool {
    pam.lines().any(|l| !l.trim_start().starts_with('#') && l.contains("pam_linux_pin_tpm.so"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_wishes_are_understood() {
        assert!(matches!(parse("change 493817 580264\n"), Some(Wish::Change(..))));
        assert!(matches!(parse("first 493817\n"), Some(Wish::First(_))));
        assert!(matches!(parse("on kde\n"), Some(Wish::Use("kde", true))));
        assert!(matches!(parse("off gnome\n"), Some(Wish::Use("gnome", false))));
        assert!(matches!(parse("off passkey\n"), Some(Wish::Use("passkey", false))));
        for line in [
            "on\n",
            "on login\n",
            "off sudo admin\n",
            "on --help\n",
            "",
            "\n",
            "change 493817\n",
            "change 493817 580264 1\n",
            "first\n",
            "first 12\n",
            "first 49381x\n",
            "remove\n",
        ] {
            assert!(parse(line).is_none(), "{line:?}");
        }
    }

    #[test]
    fn knows_the_desktop() {
        assert!(is_gnome("GNOME") && is_gnome("ubuntu:GNOME"));
        assert!(!is_gnome("KDE") && !is_gnome(""));
    }

    #[test]
    fn comments_do_not_offer_a_pin() {
        assert!(offers_pin("#%PAM-1.0\n-auth sufficient pam_linux_pin_tpm.so\n"));
        assert!(!offers_pin("# auth sufficient pam_linux_pin_tpm.so\nauth include system-auth\n"));
    }
}
