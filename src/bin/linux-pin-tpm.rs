use linux_pin_tpm::{
    Op, Pin, Reply, Request, Status, client,
    settings::{Settings, chosen},
    turkish, update,
};
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use std::{
    env,
    error::Error,
    io,
    process::{Command, ExitCode, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const USAGE: &str = "\
usage: linux-pin-tpm <set-pin|verify|status|reset|remove> [--admin] [--uid UID] [--stdin] [--socket PATH]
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

--admin  the administrator PIN: a second one, which sudo and administrator windows then
         want instead. The first time it also asks for the normal PIN
--uid    act on this account instead of the caller's (root)
--socket daemon to talk to, for testing
--stdin  read PINs from standard input, one per line, instead of prompting
exit codes: 0 ok, 1 wrong PIN, 2 blocked or locked, 3 anything else, 4 no PIN";

const KULLANIM: &str = "\
kullanım: linux-pin-tpm <set-pin|verify|status|reset|remove> [--admin] [--uid UID] [--stdin] [--socket YOL]
          linux-pin-tpm welcome | settings | watch
          linux-pin-tpm --version

  set-pin  PIN belirle veya değiştir (ilk kez ve başkası için root olarak)
  verify   PIN'i denetle
  status   PIN var mı, kaç deneme hakkı kaldı göster
  reset    çok fazla yanlış PIN'den sonra denemelere yeniden izin ver (root)
  remove   PIN'i sil (root)
  welcome  ilk PIN için rehber penceresini aç
  settings PIN'i görmek ve değiştirmek için pencere aç
  watch    yanlış PIN'lerden sonra masaüstünde haber ver; arka planda çalışır

--admin  yönetici PIN'i: ikinci bir PIN; sudo ve yönetici pencereleri artık onu ister.
         İlk seferde normal PIN'i de sorar
--uid    komutu çalıştıranın yerine bu hesap (root)
--socket konuşulacak servis, denemeler için
--stdin  PIN'leri sormak yerine standart girdiden oku, her satırda bir tane
çıkış kodları: 0 tamam, 1 yanlış PIN, 2 engelli, 3 diğer her şey, 4 PIN yok";

/// The words in the user's language.
fn say<'a>(english: &'a str, other: &'a str) -> &'a str {
    if turkish() { other } else { english }
}

fn main() -> ExitCode {
    let caller = rustix::process::getuid().as_raw();
    let (mut op, mut uid, mut admin, mut stdin) = (None, caller, false, false);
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
            "--admin" => {
                admin = true;
                true
            }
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
        eprintln!("{}", say(USAGE, KULLANIM));
        return ExitCode::from(3);
    };
    match run(op, uid, admin, caller == 0, stdin, &socket) {
        Ok(reply) => {
            let code = report(op, reply);
            if op == Op::Status && !admin && reply.status == Status::Ok {
                second(uid, &socket);
            }
            code
        }
        Err(e) => {
            eprintln!("{}: {e}", say("error", "hata"));
            ExitCode::from(3)
        }
    }
}

/// Mentions the administrator PIN, if there is one.
fn second(uid: u32, socket: &str) {
    let req = Request { op: Op::Status, uid, admin: true, pin: None, new_pin: None };
    let reply = client::call(socket.as_ref(), &req, Duration::from_secs(5));
    let Ok(Reply { status: Status::Ok | Status::Blocked, attempts_left: left }) = reply else {
        return;
    };
    if turkish() {
        println!("Yönetici PIN'i var, {left} deneme hakkın kaldı");
    } else {
        println!("administrator PIN is set, {left} attempts left");
    }
}

fn run(
    op: Op,
    uid: u32,
    admin: bool,
    root: bool,
    stdin: bool,
    socket: &str,
) -> Result<Reply, Box<dyn Error>> {
    // Other programs of the same user must not read the PIN from our memory.
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    let call = |req: &Request, seconds| {
        client::call(socket.as_ref(), req, Duration::from_secs(seconds)).map_err(|e| {
            format!("{} ({socket}): {e}", say("cannot reach the daemon", "servise ulaşılamıyor"))
        })
    };
    let mut req = Request { op, uid, admin, pin: None, new_pin: None };
    if op == Op::Verify || (op == Op::SetPin && !root) {
        req.pin = Some(read_pin("PIN: ", stdin)?);
    }
    if op == Op::SetPin && admin && root {
        let status = |admin| {
            let req = Request { op: Op::Status, uid, admin, pin: None, new_pin: None };
            call(&req, 5)
        };
        let normal = status(false)?;
        if normal.status == Status::NotEnrolled {
            return Ok(normal);
        }
        if status(true)?.status == Status::NotEnrolled {
            req.pin = Some(read_pin("Normal PIN: ", stdin)?);
        }
    }
    if op == Op::SetPin {
        req.new_pin = Some(if stdin { read_pin("", true)? } else { choose_pin()? });
    }
    // Setting a PIN waits for the disk; checking one must not keep anyone waiting.
    Ok(call(&req, if op == Op::SetPin { 30 } else { 5 })?)
}

fn settings(uid: u32, guide: bool) -> ExitCode {
    let open = || -> Result<(), Box<dyn Error>> {
        if uid == 0 {
            return Err(say(
                "root has no PIN; run this as your normal user",
                "root için PIN olmaz; bunu normal kullanıcınla çalıştır",
            )
            .into());
        }
        set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
        let own = env::current_exe()?;
        let window = own.with_file_name("linux-pin-tpm-dialog");
        let socket = client::DEFAULT_SOCKET.as_ref();
        let setup = own.with_file_name("linux-pin-tpm-setup");
        let passkey = own.with_file_name("linux-pin-tpm-passkey");
        let pkexec = "/usr/bin/pkexec".as_ref();
        let (own, window, setup, passkey) = (&own, &window, &setup, &passkey);
        Settings { own, window, setup, passkey, pkexec, socket, uid, guide }.run().map_err(|e| {
            format!("{} {}: {e}", say("cannot open", "açılamadı:"), window.display()).into()
        })
    };
    match open() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}: {e}", say("error", "hata"));
            ExitCode::from(3)
        }
    }
}

/// Tells the user about wrong PINs that the right one did not follow, and about new
/// releases.
fn watch(uid: u32) -> ! {
    let req = Request { op: Op::WrongPins, uid, admin: false, pin: None, new_pin: None };
    let mut untold = 0;
    // Not at once: there may be no network yet, and logging in is busy enough.
    let mut look = Instant::now() + Duration::from_secs(5 * 60);
    loop {
        if Instant::now() >= look {
            look = Instant::now() + Duration::from_secs(24 * 60 * 60);
            if chosen("updates").as_deref() != Some("off") {
                tell_of_update();
            }
        }
        // A daemon that is off or too old is no reason to complain.
        let reply = client::call(client::DEFAULT_SOCKET.as_ref(), &req, Duration::from_secs(5));
        if let Ok(Reply { status: Status::Ok, attempts_left: wrong }) = reply {
            untold += u32::from(wrong);
        }
        // Also forgets them, or turning the messages on would bring old ones.
        if untold > 0 && (chosen("messages").as_deref() == Some("off") || notify(untold)) {
            untold = 0;
        }
        sleep(Duration::from_secs(60));
    }
}

/// Once for each release. Without a network it is for the next day.
fn tell_of_update() {
    let Ok(Some(release)) = update::newer() else {
        return;
    };
    if update::told(&release) {
        return;
    }
    let (title, text) = if in_turkish() {
        (
            format!("PinGuin {release} çıktı"),
            "Nasıl güncelleneceği PinGuin ayarlarında, Hakkında bölümünden açılan sayfada yazıyor.",
        )
    } else {
        (
            format!("PinGuin {release} is out"),
            "How to update is on the page that opens from About in PinGuin's settings.",
        )
    };
    if message(&title, text, "1") {
        update::remember(&release);
    }
}

fn in_turkish() -> bool {
    match chosen("language").as_deref() {
        Some("tr") => true,
        Some("en") => false,
        _ => turkish(),
    }
}

fn notify(wrong: u32) -> bool {
    let (title, text) = if in_turkish() {
        (
            format!("{wrong} kez yanlış PIN girildi"),
            "Bunu yapan sen değilsen şifreni ve PIN'ini değiştir.",
        )
    } else {
        (
            format!("Wrong PIN entered {wrong} {}", if wrong == 1 { "time" } else { "times" }),
            "If that was not you, change your password and your PIN.",
        )
    };
    message(&title, text, "2")
}

/// With urgency 2 it stays until read.
fn message(title: &str, text: &str, urgency: &str) -> bool {
    // busctl comes with systemd.
    Command::new("busctl")
        .args(["--user", "--quiet", "call", "org.freedesktop.Notifications"])
        .args(["/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify"])
        .args(["susssasa{sv}i", "PinGuin", "0", "dialog-password", title, text])
        .args(["0", "1", "urgency", "y", urgency, if urgency == "2" { "0" } else { "-1" }])
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn read_pin(prompt: &str, stdin: bool) -> Result<Pin, Box<dyn Error>> {
    if !stdin {
        return pin(rpassword::prompt_password(prompt)?);
    }
    let mut line = String::with_capacity(64);
    io::stdin().read_line(&mut line)?;
    while line.ends_with(['\n', '\r']) {
        line.pop();
    }
    pin(line)
}

fn pin(raw: String) -> Result<Pin, Box<dyn Error>> {
    Pin::new(raw).map_err(|e| match turkish() {
        true => "PIN 6-12 rakam olmalı".into(),
        false => e.into(),
    })
}

fn choose_pin() -> Result<Pin, Box<dyn Error>> {
    let pin = read_pin(say("New PIN: ", "Yeni PIN: "), false)?;
    if !pin.matches(&read_pin(say("Repeat new PIN: ", "Yeni PIN, tekrar: "), false)?) {
        return Err(say("the PINs do not match", "PIN'ler aynı değil").into());
    }
    Ok(pin)
}

fn report(op: Op, reply: Reply) -> ExitCode {
    let left = reply.attempts_left;
    let (code, text) = match (reply.status, op) {
        (Status::Ok, Op::Verify) => (0, say("PIN accepted", "PIN doğru").into()),
        (Status::Ok, Op::SetPin) => (
            0,
            say(
                "PIN set\nIf your password is also just 6 to 12 digits, leave the PIN empty before typing it.",
                "PIN belirlendi\nŞifren de yalnızca 6-12 rakamsa, onu yazmadan önce PIN'i boş geç.",
            )
            .into(),
        ),
        (Status::Ok, Op::Status) => (0, if turkish() {
            format!("PIN var, {left} deneme hakkın kaldı")
        } else {
            format!("PIN is set, {left} attempts left")
        }),
        (Status::Ok, Op::Reset) => (0, say("failed attempts cleared", "yanlış denemeler sıfırlandı").into()),
        (Status::Ok, Op::Remove) => (0, say("PIN removed", "PIN silindi").into()),
        (Status::Ok, Op::PasskeyCreate | Op::PasskeySign | Op::WrongPins) => unreachable!("never sent from here"),
        (Status::WrongPin, _) => (1, if turkish() {
            format!("PIN yanlış, {left} deneme hakkın kaldı")
        } else {
            format!("wrong PIN, {left} attempts left")
        }),
        (Status::Blocked, _) => (2, say("too many wrong PINs; use your password for now", "çok fazla yanlış PIN girildi; şimdilik şifreni kullan").into()),
        (Status::TpmLocked, _) => {
            (2, say("the TPM allows no more attempts for now; use your password", "TPM şimdilik denemeye izin vermiyor; şifreni kullan").into())
        }
        (Status::NotEnrolled, _) => (4, say("no PIN is set", "PIN belirlenmemiş").into()),
        (Status::Denied, _) => (3, say("not allowed; run as root", "izin yok; root olarak çalıştır").into()),
        (Status::Invalid, _) => (3, say("invalid request", "geçersiz istek").into()),
        (Status::WeakPin, _) => (3, say("that PIN is too easy to guess", "bu PIN kolay tahmin edilir").into()),
        (Status::SamePin, _) => (3, say("the administrator PIN must differ from the normal one", "yönetici PIN'i normal PIN'den farklı olmalı").into()),
        (Status::WrongTpm, _) => (
            3,
            say(
                "this is not the TPM the PIN was set on, or it was reset. As root, remove the PIN \
                 and set it again; its passkeys are gone",
                "PIN bu TPM'de belirlenmemiş ya da TPM sıfırlanmış. Root olarak PIN'i silip \
                 yeniden belirle; passkey'leri kayboldu",
            )
            .into(),
        ),
        (Status::StalePasskey, _) => (3, say("that passkey belongs to a PIN that is gone", "bu passkey artık olmayan bir PIN'e ait").into()),
        (Status::Failed, _) => (3, say("the daemon hit an error; see its log", "serviste hata oldu; günlüğüne bak").into()),
    };
    if code == 0 {
        println!("{text}")
    } else {
        eprintln!("{text}")
    }
    ExitCode::from(code)
}
