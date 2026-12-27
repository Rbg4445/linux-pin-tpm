//! The window that asks for the PIN: a program of its own, spoken to in lines
//! of text. It gets JSON and answers `pin <account> <digits>` or `cancel`.

use crate::keys::KeyError;
use linux_pin_tpm_proto::Pin;
use serde::Serialize;
use std::{
    io::{self, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Serialize)]
pub struct Account {
    pub name: String,
    pub display: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Question {
    /// Create a passkey, or sign in with one.
    pub create: bool,
    pub site: String,
    pub accounts: Vec<Account>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The user closed the window.
    Denied,
    /// The browser no longer waits.
    Cancelled,
    TimedOut,
    Blocked,
    Failed,
    /// Nothing was asked, and the user has read why.
    Seen,
}

/// Tries the PIN on the chosen account.
pub type Attempt<'a> = dyn FnMut(usize, &Pin) -> Result<(), KeyError> + 'a;

pub trait Ask: Send + Sync {
    /// Asks until an attempt succeeds.
    fn ask(
        &self,
        question: &Question,
        cancel: &AtomicBool,
        attempt: &mut Attempt,
    ) -> Result<(), Refusal>;
    /// Says why there is nothing to ask.
    fn tell(&self, question: &Question, cancel: &AtomicBool, problem: &'static str) -> Refusal;
}

pub struct Window {
    pub program: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Message<'a> {
    Question(&'a Question),
    Wrong(u8),
    /// The window shows it for a moment and closes itself.
    Done,
    /// Shown until the user closes the window.
    Problem(&'static str),
    /// The website that a problem is about.
    About(&'a str),
}

struct Running {
    program: Child,
    input: UnixStream,
}

impl Running {
    /// Sockets, not pipes: until the window has protected itself, other programs
    /// of the user could open its pipes through /proc and keep them.
    fn start(program: &Path) -> io::Result<(Running, UnixStream)> {
        let (input, stdin) = UnixStream::pair()?;
        let (output, stdout) = UnixStream::pair()?;
        let program = Command::new(program)
            .stdin(OwnedFd::from(stdin))
            .stdout(OwnedFd::from(stdout))
            .spawn()?;
        Ok((Running { program, input }, output))
    }

    fn say(&mut self, message: &Message) -> bool {
        let mut line = serde_json::to_vec(message).expect("plain data");
        line.push(b'\n');
        self.input.write_all(&line).is_ok()
    }

    fn close(mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }

    /// Lets it finish what it shows, without making the browser wait.
    fn leave(self) {
        let Running { mut program, input } = self;
        drop(input);
        thread::spawn(move || program.wait());
    }
}

impl Window {
    fn run(
        &self,
        first: &[Message],
        cancel: &AtomicBool,
        attempt: &mut Attempt,
    ) -> Result<(), Refusal> {
        let (mut window, output) = match Running::start(&self.program) {
            Ok(started) => started,
            Err(e) => {
                eprintln!("cannot open {}: {e}", self.program.display());
                return Err(Refusal::Failed);
            }
        };
        let (sender, answers) = channel();
        thread::spawn(move || {
            while let Some(line) = read_line(&output) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        if !first.iter().all(|message| window.say(message)) {
            window.close();
            return Err(Refusal::Failed);
        }
        let deadline = Instant::now() + PATIENCE;
        let refusal = loop {
            if cancel.load(Ordering::Relaxed) {
                break Refusal::Cancelled;
            }
            if Instant::now() > deadline {
                break Refusal::TimedOut;
            }
            let line = match answers.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break Refusal::Denied,
            };
            let Some((account, pin)) = parse(&line) else {
                break if line.trim_end() == "seen" { Refusal::Seen } else { Refusal::Denied };
            };
            match attempt(account, &pin) {
                Ok(()) => {
                    window.say(&Message::Done);
                    window.leave();
                    return Ok(());
                }
                Err(KeyError::WrongPin(left)) => {
                    window.say(&Message::Wrong(left));
                }
                Err(e) => {
                    let (problem, refusal) = match e {
                        KeyError::Blocked => ("blocked", Refusal::Blocked),
                        KeyError::Stale => ("stale", Refusal::Failed),
                        KeyError::NoPin => ("nopin", Refusal::Failed),
                        _ => ("failed", Refusal::Failed),
                    };
                    window.say(&Message::Problem(problem));
                    window.leave();
                    return Err(refusal);
                }
            }
        };
        window.close();
        Err(refusal)
    }
}

impl Ask for Window {
    fn ask(
        &self,
        question: &Question,
        cancel: &AtomicBool,
        attempt: &mut Attempt,
    ) -> Result<(), Refusal> {
        self.run(&[Message::Question(question)], cancel, attempt)
    }

    fn tell(&self, about: &Question, cancel: &AtomicBool, problem: &'static str) -> Refusal {
        let messages = [Message::About(&about.site), Message::Problem(problem)];
        self.run(&messages, cancel, &mut |_, _| Err(KeyError::Other))
            .err()
            .unwrap_or(Refusal::Failed)
    }
}

/// Byte by byte, since a buffer in between would keep the PIN.
fn read_line(mut from: impl Read) -> Option<Zeroizing<String>> {
    let mut line = Zeroizing::new(String::with_capacity(64));
    loop {
        let mut byte = Zeroizing::new([0]);
        from.read_exact(&mut *byte).ok()?;
        match byte[0] {
            b'\n' => return Some(line),
            b if b.is_ascii() && line.len() < 64 => line.push(b.into()),
            _ => return None,
        }
    }
}

fn parse(line: &str) -> Option<(usize, Pin)> {
    let (account, pin) = line.trim_end().strip_prefix("pin ")?.split_once(' ')?;
    Some((account.parse().ok()?, Pin::new(pin.to_owned()).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    /// A website must not find out about a passkey while nobody is there.
    #[test]
    fn only_a_click_counts_as_seen() {
        let dir = std::env::temp_dir().join(format!("lpt-seen-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let program = dir.join("window");
        let question = Question { create: true, site: "example.com".into(), accounts: Vec::new() };
        for (answer, expected) in [("echo seen", Refusal::Seen), ("exit", Refusal::Denied)] {
            let script = format!(
                "#!/bin/sh\nread -r a; read -r b\n[ \"$a$b\" = '{}' ] || echo pin\n{answer}\n",
                r#"{"about":"example.com"}{"problem":"exists"}"#
            );
            fs::write(&program, script).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            let window = Window { program: program.clone() };
            assert_eq!(window.tell(&question, &AtomicBool::new(false), "exists"), expected);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nobody_can_open_the_way_the_pin_takes() {
        let (window, _output) = Running::start(Path::new("cat")).unwrap();
        let fds = PathBuf::from(format!("/proc/{}/fd", window.program.id()));
        for fd in ["0", "1"] {
            assert!(fs::read_link(fds.join(fd)).unwrap().to_str().unwrap().starts_with("socket:"));
            let options = [(true, false), (false, true)];
            for (read, write) in options {
                assert!(fs::OpenOptions::new().read(read).write(write).open(fds.join(fd)).is_err());
            }
        }
        window.close();
    }
}
