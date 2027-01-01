//! `linux-pin-tpm settings`: the window that shows the state of the PIN and
//! changes it, and turns its uses on and off; as `welcome`, a guide to the first
//! PIN. The window is a program of its own, spoken to in lines of text.

use crate::{Op, Pin, Reply, Request, Status, client, update};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::{
        fd::OwnedFd,
        unix::{fs::MetadataExt, net::UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};
use zeroize::Zeroizing;

enum Wish {
    /// The administrator PIN if true, like the next ones.
    Change(bool, Pin, Pin),
    First(Pin),
    /// The first administrator PIN, after the normal one.
    FirstAdmin(Pin, Pin),
    /// Ask for the PIN in this place, or no longer.
    Use(&'static str, bool),
    /// Delete the PIN, or allow attempts again. Root does that.
    AsRoot(bool, &'static str),
    /// Forget the passkey with this ID.
    Forget(String),
    /// Look for a newer release.
    Update,
    /// Look for what weakens the PIN, and say it in Turkish or not.
    Check(bool),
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
    /// The one that knows the passkeys.
    pub passkey: &'a Path,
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
            let answer = match wish {
                Wish::Check(turkish) => self.check(turkish),
                // The number, nothing if this is the newest, "?" if that is not known.
                Wish::Update => {
                    let release = update::newer().map_or("?".into(), Option::unwrap_or_default);
                    format!("{{\"update\":\"{release}\"}}\n")
                }
                wish => {
                    let (result, left) = self.fulfil(wish);
                    format!("{{\"result\":\"{result}\",\"left\":{left}}}\n")
                }
            };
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
        "change" => Wish::Change(false, pin()?, pin()?),
        "admin-change" => Wish::Change(true, pin()?, pin()?),
        "first" => Wish::First(pin()?),
        "admin-first" => Wish::FirstAdmin(pin()?, pin()?),
        "on" | "off" => {
            let place = words.next()?;
            Wish::Use(PLACES.into_iter().find(|p| *p == place)?, kind == "on")
        }
        "remove" => Wish::AsRoot(false, "remove"),
        "reset" => Wish::AsRoot(false, "reset"),
        "admin-remove" => Wish::AsRoot(true, "remove"),
        "admin-reset" => Wish::AsRoot(true, "reset"),
        "forget" => {
            let id = words.next()?;
            let hex = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit());
            Wish::Forget(hex.then(|| id.to_owned())?)
        }
        "update" => Wish::Update,
        "check" => Wish::Check(match words.next()? {
            "tr" => true,
            "en" => false,
            _ => return None,
        }),
        _ => return None,
    };
    words.next().is_none().then_some(wish)
}

impl Settings<'_> {
    fn ask(&self, op: Op, admin: bool, pin: Option<Pin>, new_pin: Option<Pin>) -> Option<Reply> {
        let req = Request { op, uid: self.uid, admin, pin, new_pin };
        // Setting a PIN waits for the disk.
        let seconds = if op == Op::SetPin { 30 } else { 5 };
        client::call(self.socket, &req, Duration::from_secs(seconds)).ok()
    }

    fn fulfil(&self, wish: Wish) -> (&'static str, u8) {
        match wish {
            Wish::Change(admin, old, new) => {
                match self.ask(Op::SetPin, admin, Some(old), Some(new)) {
                    Some(reply) => (name(reply.status), reply.attempts_left),
                    None => ("failed", 0),
                }
            }
            // Root could also replace a PIN, but that would make the passkeys useless.
            Wish::First(new) => match self.ask(Op::Status, false, None, None) {
                Some(Reply { status: Status::NotEnrolled, .. }) => (self.first(None, &new), 0),
                _ => ("failed", 0),
            },
            Wish::FirstAdmin(normal, new) => self.first_admin(normal, &new),
            Wish::Use(place, on) => (self.switch(place, on), 0),
            Wish::AsRoot(admin, what) => (self.as_root(admin, what), 0),
            Wish::Forget(id) => {
                let mut program = Command::new(self.passkey);
                let done = program.args(["--delete", &id]).stdin(Stdio::null()).status();
                (if done.is_ok_and(|s| s.success()) { "ok" } else { "failed" }, 0)
            }
            Wish::Check(_) | Wish::Update => unreachable!("answered before"),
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
        Status::SamePin => "same",
        _ => "failed",
    }
}

impl Settings<'_> {
    /// The daemon checks all of this again. Here it only saves the user from typing the
    /// password for nothing, and tells what is wrong.
    fn first_admin(&self, normal: Pin, new: &Pin) -> (&'static str, u8) {
        if !matches!(
            self.ask(Op::Status, true, None, None),
            Some(Reply { status: Status::NotEnrolled, .. })
        ) {
            return ("failed", 0);
        }
        if normal.matches(new) {
            return ("same", 0);
        }
        match self.ask(Op::Verify, false, Some(normal.clone()), None) {
            Some(Reply { status: Status::Ok, attempts_left }) => {
                (self.first(Some(&normal), new), attempts_left)
            }
            Some(reply) => (name(reply.status), reply.attempts_left),
            None => ("failed", 0),
        }
    }

    /// The first PIN needs root, and so the password: polkit asks for it. With `normal`
    /// it is the first administrator PIN.
    fn first(&self, normal: Option<&Pin>, pin: &Pin) -> &'static str {
        if pin.is_weak() {
            return "weak";
        }
        let set = || -> io::Result<Option<i32>> {
            let (mut ours, stdin) = UnixStream::pair()?;
            let mut child = Command::new(self.pkexec)
                .arg(self.own)
                .args(["set-pin", "--stdin", "--uid", &self.uid.to_string()])
                .args(normal.map(|_| "--admin"))
                .stdin(OwnedFd::from(stdin))
                .stdout(Stdio::null())
                .spawn()?;
            let mut line = Zeroizing::new(Vec::with_capacity(32));
            for pin in normal.into_iter().chain([pin]) {
                line.extend_from_slice(pin.as_bytes());
                line.push(b'\n');
            }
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

    fn as_root(&self, admin: bool, what: &str) -> &'static str {
        let done = Command::new(self.pkexec)
            .arg(self.own)
            .args([what, "--uid", &self.uid.to_string()])
            .args(admin.then_some("--admin"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status();
        match done.map(|status| status.code()) {
            Ok(Some(0)) => "ok",
            Ok(Some(126)) => "cancelled",
            _ => "failed",
        }
    }

    /// What `setup.sh check` says, line by line. It runs as the user.
    fn check(&self, turkish: bool) -> String {
        let output = Command::new(self.setup)
            .arg("check")
            .env_remove("LC_ALL")
            .env("LC_MESSAGES", if turkish { "tr_TR.UTF-8" } else { "C" })
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        // The last line is about the whole; the window has its own words for that.
        let marked = |l: &&str| l.starts_with("- ") || l.starts_with("! ");
        let lines: Vec<String> =
            text.unwrap_or_default().lines().filter(marked).map(quoted).collect();
        format!("{{\"check\":[{}]}}\n", lines.join(","))
    }

    /// As JSON, on one line. `null` if they cannot be read.
    fn passkeys(&self) -> String {
        let output = Command::new(self.passkey)
            .args(["--list", "yes"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        if output.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            return "[]".into(); // not installed, so there never were any
        }
        let text = output
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|t| t.trim_end().to_owned());
        text.filter(|t| t.starts_with('[') && !t.contains('\n')).unwrap_or("null".into())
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

    /// One line of JSON. Apart from the passkeys, which come as JSON, only our own
    /// words go in, so nothing needs escaping.
    fn state(&self) -> String {
        let (uid, guide) = (self.uid, self.guide);
        let about = |admin| match self.ask(Op::Status, admin, None, None) {
            Some(Reply { status: Status::Ok, attempts_left }) => ("set", attempts_left),
            Some(Reply { status: Status::Blocked, .. }) => ("blocked", 0),
            Some(Reply { status: Status::NotEnrolled, .. }) => ("none", 0),
            _ => ("unknown", 0),
        };
        let ((pin, left), (second, second_left)) = (about(false), about(true));
        let uses: Vec<String> =
            PLACES.into_iter().filter(|p| in_use(p)).map(|p| format!("\"{p}\"")).collect();
        let uses = uses.join(",");
        let switches = belongs_to_root(self.setup);
        let gnome = is_gnome(&env::var("XDG_CURRENT_DESKTOP").unwrap_or_default());
        let (version, passkeys) = (env!("CARGO_PKG_VERSION"), self.passkeys());
        format!(
            "{{\"state\":{{\"version\":\"{version}\",\"passkeys\":{passkeys},\"pin\":\"{pin}\",\"left\":{left},\"second\":\"{second}\",\"secondLeft\":{second_left},\"uid\":{uid},\"uses\":[{uses}],\"switches\":{switches},\"gnome\":{gnome},\"guide\":{guide}}}}}\n"
        )
    }
}

/// As a JSON string.
fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            c if c.is_control() => quoted.push(' '),
            c => quoted.push(c),
        }
    }
    quoted + "\""
}

/// What the user chose in the window, which keeps it in a small file:
/// one `name=value` per line. Only matters for messages and words.
pub fn chosen(name: &str) -> Option<String> {
    let config = env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty());
    let config = config
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".config")))?;
    value(&fs::read_to_string(config.join("linux-pin-tpm.ini")).ok()?, name)
}

fn value(file: &str, name: &str) -> Option<String> {
    let value = file.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('='))?;
    Some(value.trim().to_owned())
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
        assert!(matches!(parse("remove\n"), Some(Wish::AsRoot(false, "remove"))));
        assert!(matches!(parse("reset\n"), Some(Wish::AsRoot(false, "reset"))));
        assert!(matches!(parse("admin-first 493817 580264\n"), Some(Wish::FirstAdmin(..))));
        assert!(matches!(parse("admin-change 493817 580264\n"), Some(Wish::Change(true, ..))));
        assert!(matches!(parse("admin-remove\n"), Some(Wish::AsRoot(true, "remove"))));
        assert!(matches!(parse("update\n"), Some(Wish::Update)));
        assert!(matches!(parse("check tr\n"), Some(Wish::Check(true))));
        assert!(matches!(parse("forget 0aF9\n"), Some(Wish::Forget(id)) if id == "0aF9"));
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
            "remove 0\n",
            "admin-first 493817\n",
            "admin-remove 0\n",
            "admin\n",
            "reset --uid 0\n",
            "check\n",
            "check de\n",
            "update now\n",
            "forget\n",
            "forget \n",
            "forget --data\n",
            "forget ab cd\n",
        ] {
            assert!(parse(line).is_none(), "{line:?}");
        }
    }

    #[test]
    fn words_of_others_stay_inside_their_string() {
        assert_eq!(quoted("! a \"b\" \\ c\td ş"), r#""! a \"b\" \\ c d ş""#);
    }

    #[test]
    fn reads_what_was_chosen() {
        let file = "[General]\nlanguage=tr\nmessages=off\n";
        assert_eq!(value(file, "messages").as_deref(), Some("off"));
        assert_eq!(value(file, "message"), None);
        assert_eq!(value(file, "theme"), None);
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
