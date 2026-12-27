use linux_pin_tpm::{Op, Pin, Reply, Request, Status, client, settings::Settings};
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use std::{
    env,
    error::Error,
    io,
    process::{Command, ExitCode, Stdio},
    thread::sleep,
    time::Duration,
};

const USAGE: &str = "\
usage: linux-pin-tpm <set-pin|verify|status|reset|remove> [--uid UID] [--stdin] [--socket PATH]
       linux-pin-tpm welcome | settings | watch
       linux-pin-tpm --version

  set-pin  set or change the PIN (the first time, and for others, as root)
  verify   check the PIN
  status   show whether a PIN is set and how many attempts are left
  reset    allow attempts again after too many wrong PINs (root)
  remove   delete the PIN (root)
  welcome  open a window that guides to the first PIN
  settings open a window to see and change the PIN
  watch    show a message on the desktop after wrong PINs; runs in the background

--uid    act on this account instead of the caller's (root)
--socket daemon to talk to, for testing
--stdin  read PINs from standard input, one per line, instead of prompting
exit codes: 0 ok, 1 wrong PIN, 2 blocked or locked, 3 anything else";

fn main() -> ExitCode {
    let caller = rustix::process::getuid().as_raw();
    let (mut op, mut uid, mut stdin) = (None, caller, false);
    // Not from the environment: that could send root's PIN entry elsewhere.
    let mut socket = client::DEFAULT_SOCKET.to_string();
    if std::env::args().skip(1).eq(["--version"]) {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    for (name, guide) in [("settings", false), ("welcome", true)] {
        if std::env::args().skip(1).eq([name]) {
            return settings(caller, guide);
        }
    }
    if std::env::args().skip(1).eq(["watch"]) {
        watch(caller);
    }
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let ok = match arg.as_str() {
            "set-pin" if op.is_none() => op.replace(Op::SetPin).is_none(),
            "verify" if op.is_none() => op.replace(Op::Verify).is_none(),
            "status" if op.is_none() => op.replace(Op::Status).is_none(),
            "reset" if op.is_none() => op.replace(Op::Reset).is_none(),
            "remove" if op.is_none() => op.replace(Op::Remove).is_none(),
            "--stdin" => {
                stdin = true;
                true
            }
            "--socket" => args.next().map(|v| socket = v).is_some(),
            "--uid" => args.next().and_then(|v| v.parse().ok()).map(|v| uid = v).is_some(),
            _ => false,
        };
        if !ok {
            op = None;
            break;
        }
    }
    let Some(op) = op else {
        eprintln!("{USAGE}");
        return ExitCode::from(3);
    };
    match run(op, uid, caller == 0, stdin, &socket) {
        Ok(reply) => report(op, reply),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(3)
        }
    }
}

fn run(op: Op, uid: u32, root: bool, stdin: bool, socket: &str) -> Result<Reply, Box<dyn Error>> {
    // Other programs of the same user must not read the PIN from our memory.
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    let mut req = Request { op, uid, pin: None, new_pin: None };
    if op == Op::Verify || (op == Op::SetPin && !root) {
        req.pin = Some(read_pin("PIN: ", stdin)?);
    }
    if op == Op::SetPin {
        req.new_pin = Some(if stdin { read_pin("", true)? } else { choose_pin()? });
    }
    // Setting a PIN waits for the disk; checking one must not keep anyone waiting.
    let timeout = Duration::from_secs(if op == Op::SetPin { 30 } else { 5 });
    client::call(socket.as_ref(), &req, timeout)
        .map_err(|e| format!("cannot reach the daemon at {socket}: {e}").into())
}

fn settings(uid: u32, guide: bool) -> ExitCode {
    let open = || -> Result<(), Box<dyn Error>> {
        if uid == 0 {
            return Err("root has no PIN; run this as your normal user".into());
        }
        set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
        let own = env::current_exe()?;
        let window = own.with_file_name("linux-pin-tpm-dialog");
        let socket = client::DEFAULT_SOCKET.as_ref();
        Settings { own: &own, window: &window, socket, uid, guide }
            .run()
            .map_err(|e| format!("cannot open {}: {e}", window.display()).into())
    };
    match open() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(3)
        }
    }
}

/// Tells the user about wrong PINs that the right one did not follow.
fn watch(uid: u32) -> ! {
    let req = Request { op: Op::WrongPins, uid, pin: None, new_pin: None };
    let mut untold = 0;
    loop {
        // A daemon that is off or too old is no reason to complain.
        let reply = client::call(client::DEFAULT_SOCKET.as_ref(), &req, Duration::from_secs(5));
        if let Ok(Reply { status: Status::Ok, attempts_left: wrong }) = reply {
            untold += u32::from(wrong);
        }
        if untold > 0 && notify(untold) {
            untold = 0;
        }
        sleep(Duration::from_secs(60));
    }
}

fn notify(wrong: u32) -> bool {
    let language = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let (title, text) = if language.starts_with("tr") {
        (
            format!("{wrong} kez yanlış PIN girildi"),
            "Bunu yapan siz değilseniz şifrenizi ve PIN'inizi değiştirin.",
        )
    } else {
        (
            format!("Wrong PIN entered {wrong} {}", if wrong == 1 { "time" } else { "times" }),
            "If that was not you, change your password and your PIN.",
        )
    };
    // busctl comes with systemd. Urgency 2 and no timeout: it stays until read.
    Command::new("busctl")
        .args(["--user", "--quiet", "call", "org.freedesktop.Notifications"])
        .args(["/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify"])
        .args(["susssasa{sv}i", "linux-pin-tpm", "0", "dialog-password", &title, text])
        .args(["0", "1", "urgency", "y", "2", "0"])
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn read_pin(prompt: &str, stdin: bool) -> Result<Pin, Box<dyn Error>> {
    if !stdin {
        return Ok(Pin::new(rpassword::prompt_password(prompt)?)?);
    }
    let mut line = String::with_capacity(64);
    io::stdin().read_line(&mut line)?;
    while line.ends_with(['\n', '\r']) {
        line.pop();
    }
    Ok(Pin::new(line)?)
}

fn choose_pin() -> Result<Pin, Box<dyn Error>> {
    let pin = read_pin("New PIN: ", false)?;
    if !pin.matches(&read_pin("Repeat new PIN: ", false)?) {
        return Err("the PINs do not match".into());
    }
    Ok(pin)
}

fn report(op: Op, reply: Reply) -> ExitCode {
    let left = reply.attempts_left;
    let (code, text) = match (reply.status, op) {
        (Status::Ok, Op::Verify) => (0, "PIN accepted".into()),
        (Status::Ok, Op::SetPin) => (
            0,
            "PIN set\nIf your password is also just 6 to 12 digits, leave the PIN empty before typing it."
                .into(),
        ),
        (Status::Ok, Op::Status) => (0, format!("PIN is set, {left} attempts left")),
        (Status::Ok, Op::Reset) => (0, "failed attempts cleared".into()),
        (Status::Ok, Op::Remove) => (0, "PIN removed".into()),
        (Status::Ok, Op::PasskeyCreate | Op::PasskeySign | Op::WrongPins) => unreachable!("never sent from here"),
        (Status::WrongPin, _) => (1, format!("wrong PIN, {left} attempts left")),
        (Status::Blocked, _) => (2, "too many wrong PINs; use your password for now".into()),
        (Status::TpmLocked, _) => {
            (2, "the TPM allows no more attempts for now; use your password".into())
        }
        (Status::NotEnrolled, _) => (3, "no PIN is set".into()),
        (Status::Denied, _) => (3, "not allowed; run as root".into()),
        (Status::Invalid, _) => (3, "invalid request".into()),
        (Status::WeakPin, _) => (3, "that PIN is too easy to guess".into()),
        (Status::WrongTpm, _) => (
            3,
            "this is not the TPM the PIN was set on, or it was reset. As root, remove the PIN \
             and set it again; its passkeys are gone"
                .into(),
        ),
        (Status::StalePasskey, _) => (3, "that passkey belongs to a PIN that is gone".into()),
        (Status::Failed, _) => (3, "the daemon hit an error; see its log".into()),
    };
    if code == 0 {
        println!("{text}")
    } else {
        eprintln!("{text}")
    }
    ExitCode::from(code)
}
