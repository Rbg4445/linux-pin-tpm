//! Access rules, attempt limits and the socket. Need `swtpm` and `tpm2-tools`.

mod common;

use common::{Swtpm, pin};
use linux_pin_tpm::{
    MAX_FAILURES, Op, Request, Service, Status, client, pinkdf::Params, settings::Settings,
};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::PathBuf,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};

const ALICE: u32 = 1000;
const BOB: u32 = 1001;

fn request(op: Op, uid: u32, old: Option<&str>, new: Option<&str>) -> Request {
    Request { op, uid, admin: false, pin: old.map(pin), new_pin: new.map(pin) }
}

/// The same about the administrator PIN.
fn second(op: Op, uid: u32, old: Option<&str>, new: Option<&str>) -> Request {
    Request { admin: true, ..request(op, uid, old, new) }
}

fn verify(service: &mut Service, uid: u32, p: &str) -> Status {
    service.handle(uid, &request(Op::Verify, uid, Some(p), None)).status
}

fn enroll(service: &mut Service, uid: u32, p: &str) {
    let reply = service.handle(0, &request(Op::SetPin, uid, None, Some(p)));
    assert_eq!(reply.status, Status::Ok);
}

fn start(max_tries: u32) -> (Swtpm, Service) {
    let tpm = Swtpm::start();
    tpm.dictionary_lockout(&["-s", "-n", &max_tries.to_string(), "-t", "1000", "-l", "1000"]);
    let service = service(&tpm).unwrap();
    (tpm, service)
}

fn service(tpm: &Swtpm) -> linux_pin_tpm::Result<Service> {
    Service::new(state(tpm), tpm.source(), Params::MINIMUM)
}

fn state(tpm: &Swtpm) -> PathBuf {
    tpm.dir.join("state")
}

#[test]
fn users_cannot_act_for_others_or_enroll_themselves() {
    let (_tpm, mut s) = start(32);
    let first = request(Op::SetPin, ALICE, None, Some("493817"));
    assert_eq!(s.handle(ALICE, &first).status, Status::Denied);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::NotEnrolled);
    enroll(&mut s, ALICE, "493817");

    for op in [Op::Verify, Op::SetPin, Op::Status, Op::Reset, Op::Remove] {
        let reply = s.handle(BOB, &request(op, ALICE, Some("493817"), Some("580264")));
        assert_eq!((reply.status, reply.attempts_left), (Status::Denied, 0), "{op:?}");
    }
    for op in [Op::Reset, Op::Remove] {
        assert_eq!(s.handle(ALICE, &request(op, ALICE, None, None)).status, Status::Denied);
    }
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
}

#[test]
fn changing_the_pin_needs_the_old_one() {
    let (_tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    let mut change = |old, new| s.handle(ALICE, &request(Op::SetPin, ALICE, old, Some(new)));
    assert_eq!(change(None, "580264").status, Status::Invalid);
    let wrong = change(Some("000000"), "580264");
    assert_eq!((wrong.status, wrong.attempts_left), (Status::WrongPin, MAX_FAILURES - 1));
    assert_eq!(change(Some("493817"), "580264").status, Status::Ok);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::WrongPin);
    assert_eq!(verify(&mut s, ALICE, "580264"), Status::Ok);
}

#[test]
fn the_administrator_pin_is_a_pin_of_its_own() {
    let (tpm, mut s) = start(64);
    let set = |old, new| second(Op::SetPin, ALICE, old, Some(new));
    let ask = |s: &mut Service, who, op| s.handle(who, &second(op, ALICE, None, None)).status;
    // Not without a normal PIN, not by the user alone, not the same one twice.
    assert_eq!(s.handle(0, &set(Some("493817"), "716093")).status, Status::NotEnrolled);
    enroll(&mut s, ALICE, "493817");
    assert_eq!(ask(&mut s, ALICE, Op::Status), Status::NotEnrolled);
    assert_eq!(s.handle(ALICE, &set(Some("493817"), "716093")).status, Status::Denied);
    assert_eq!(s.handle(0, &set(None, "716093")).status, Status::Invalid);
    assert_eq!(s.handle(0, &set(Some("000000"), "716093")).status, Status::WrongPin);
    assert_eq!(s.handle(0, &set(Some("493817"), "493817")).status, Status::SamePin);
    assert_eq!(s.handle(0, &set(Some("493817"), "123456")).status, Status::WeakPin);
    assert_eq!(ask(&mut s, ALICE, Op::Status), Status::NotEnrolled);
    assert_eq!(s.handle(0, &set(Some("493817"), "716093")).status, Status::Ok);

    // Neither stands in for the other.
    let check = |s: &mut Service, p| {
        let reply = s.handle(ALICE, &second(Op::Verify, ALICE, Some(p), None));
        (reply.status, reply.attempts_left)
    };
    assert_eq!(check(&mut s, "716093"), (Status::Ok, MAX_FAILURES));
    assert_eq!(verify(&mut s, ALICE, "716093"), Status::WrongPin);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
    let create = second(Op::PasskeyCreate, ALICE, Some("716093"), None);
    assert_eq!(s.handle_passkey(ALICE, &create, &[]).0.status, Status::Invalid);

    // Who knows only the normal PIN cannot change or remove it, nor can others.
    assert_eq!(s.handle(ALICE, &set(Some("493817"), "580264")).status, Status::WrongPin);
    for op in [Op::Reset, Op::Remove] {
        assert_eq!(ask(&mut s, ALICE, op), Status::Denied);
    }
    assert_eq!(ask(&mut s, BOB, Op::Status), Status::Denied);
    assert_eq!(s.handle(ALICE, &set(Some("716093"), "580264")).status, Status::Ok);

    // Each has a block of its own, which survives a restart.
    for left in (0..MAX_FAILURES).rev() {
        assert_eq!(check(&mut s, "493817"), (Status::WrongPin, left));
    }
    let mut s = service(&tpm).unwrap();
    assert_eq!(check(&mut s, "580264").0, Status::Blocked);
    assert_eq!(ask(&mut s, ALICE, Op::Status), Status::Blocked);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
    assert_eq!(s.handle(0, &request(Op::Reset, ALICE, None, None)).status, Status::Ok);
    assert_eq!(check(&mut s, "580264").0, Status::Blocked, "that was for the normal one");
    assert_eq!(ask(&mut s, 0, Op::Reset), Status::Ok);
    assert_eq!(check(&mut s, "580264").0, Status::Ok);

    // Removing it leaves the normal one; removing the normal one takes both.
    assert_eq!(ask(&mut s, 0, Op::Remove), Status::Ok);
    assert_eq!(ask(&mut s, ALICE, Op::Status), Status::NotEnrolled);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
    assert_eq!(s.handle(0, &set(Some("493817"), "716093")).status, Status::Ok);
    assert_eq!(check(&mut s, "000000").0, Status::WrongPin);
    assert_eq!(s.handle(0, &request(Op::Remove, ALICE, None, None)).status, Status::Ok);
    assert_eq!(fs::read_dir(state(&tpm)).unwrap().count(), 0, "something is left");
}

/// Who knows only the normal PIN must not be able to hide guesses at the other one.
#[test]
fn the_normal_pin_does_not_hide_guesses_at_the_administrator_pin() {
    let (tpm, mut s) = start(64);
    enroll(&mut s, ALICE, "493817");
    let set = second(Op::SetPin, ALICE, Some("493817"), Some("716093"));
    assert_eq!(s.handle(0, &set).status, Status::Ok);
    for admin in [true, false] {
        let guess = Request { admin, ..request(Op::Verify, ALICE, Some("000000"), None) };
        let other = if admin { "493817" } else { "716093" };
        let right = Request { admin: !admin, ..request(Op::Verify, ALICE, Some(other), None) };
        assert_eq!(s.handle(ALICE, &guess).status, Status::WrongPin);
        assert_eq!(s.handle(ALICE, &right).status, Status::Ok);
        let name = if admin { "1000.admin.wrong" } else { "1000.wrong" };
        let file = state(&tpm).join(name);
        let mut data = fs::read(&file).unwrap_or_else(|_| panic!("{name} was forgotten"));
        data[8..].fill(0); // as if it had happened long ago
        fs::write(&file, data).unwrap();
    }
    let told = s.handle(ALICE, &request(Op::WrongPins, ALICE, None, None));
    assert_eq!((told.status, told.attempts_left), (Status::Ok, 2), "both are reported");
}

/// A damaged file must not turn into "there is none", for which the normal PIN counts.
#[test]
fn a_damaged_administrator_pin_is_not_a_missing_one() {
    let (tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    let set = second(Op::SetPin, ALICE, Some("493817"), Some("716093"));
    assert_eq!(s.handle(0, &set).status, Status::Ok);
    fs::write(state(&tpm).join("1000.admin.pinkey"), b"").unwrap();
    let status = s.handle(0, &second(Op::Status, ALICE, None, None)).status;
    assert_eq!(status, Status::Failed);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
}

#[test]
fn only_the_user_hears_about_wrong_pins() {
    let (tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    let ask = |s: &mut Service, caller| {
        let reply = s.handle(caller, &request(Op::WrongPins, ALICE, None, None));
        (reply.status, reply.attempts_left)
    };
    assert_eq!(verify(&mut s, ALICE, "000000"), Status::WrongPin);
    assert_eq!(ask(&mut s, ALICE), (Status::Ok, 0), "the right PIN may still follow");

    // As if it had happened long ago: the last eight bytes are the time.
    let file = state(&tpm).join(format!("{ALICE}.wrong"));
    let mut data = fs::read(&file).unwrap();
    data[8..].fill(0);
    fs::write(&file, data).unwrap();
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
    for other in [0, BOB] {
        assert_eq!(ask(&mut s, other), (Status::Denied, 0));
    }
    assert_eq!(ask(&mut s, ALICE), (Status::Ok, 1));
    assert_eq!(ask(&mut s, ALICE), (Status::Ok, 0));

    // Even without a place to write it down, the PIN works.
    fs::create_dir(state(&tpm).join(format!("{ALICE}.wrong.tmp"))).unwrap();
    assert_eq!(verify(&mut s, ALICE, "000000"), Status::WrongPin);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
}

#[test]
fn weak_pins_are_refused_even_from_root() {
    let (_tpm, mut s) = start(32);
    let reply = s.handle(0, &request(Op::SetPin, ALICE, None, Some("123456")));
    assert_eq!(reply.status, Status::WeakPin);
    assert_eq!(verify(&mut s, ALICE, "123456"), Status::NotEnrolled);
}

#[test]
fn user_is_blocked_before_the_tpm_and_root_can_unblock() {
    let (tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    enroll(&mut s, BOB, "716093");
    for left in (0..MAX_FAILURES).rev() {
        let reply = s.handle(ALICE, &request(Op::Verify, ALICE, Some("000000"), None));
        assert_eq!((reply.status, reply.attempts_left), (Status::WrongPin, left));
    }
    // Survives a restart of the service.
    let mut s = service(&tpm).unwrap();
    for _ in 0..3 {
        assert_eq!(verify(&mut s, ALICE, "493817"), Status::Blocked);
    }
    let change = request(Op::SetPin, ALICE, Some("493817"), Some("580264"));
    assert_eq!(s.handle(ALICE, &change).status, Status::Blocked);
    assert_eq!(tpm.engine().lockout_status().unwrap().failed_attempts, MAX_FAILURES.into());
    assert_eq!(verify(&mut s, BOB, "716093"), Status::Ok);

    assert_eq!(s.handle(0, &request(Op::Reset, ALICE, None, None)).status, Status::Ok);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
}

#[test]
fn last_tpm_attempts_are_never_used() {
    let (tpm, mut s) = start(4);
    enroll(&mut s, ALICE, "493817");
    for _ in 0..3 {
        assert_eq!(verify(&mut s, ALICE, "000000"), Status::WrongPin);
    }
    let reply = s.handle(ALICE, &request(Op::Verify, ALICE, Some("000000"), None));
    assert_eq!((reply.status, reply.attempts_left), (Status::TpmLocked, MAX_FAILURES - 3));
    assert_eq!(tpm.engine().lockout_status().unwrap().failed_attempts, 3);
}

#[test]
fn damaged_or_exposed_state_fails_closed() {
    let (tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    assert_eq!(verify(&mut s, ALICE, "000000"), Status::WrongPin);
    let fails = state(&tpm).join("1000.fails");
    assert_eq!(fs::metadata(&fails).unwrap().permissions().mode() & 0o777, 0o600);
    for junk in [&b""[..], b"00"] {
        fs::write(&fails, junk).unwrap();
        assert_eq!(verify(&mut s, ALICE, "493817"), Status::Failed);
    }
    // A damaged key does not say which TPM to trust, so root must remove it.
    fs::write(state(&tpm).join("1000.pinkey"), b"").unwrap();
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Failed);
    let again = request(Op::SetPin, ALICE, None, Some("580264"));
    assert_eq!(s.handle(0, &again).status, Status::Failed);
    assert_eq!(s.handle(0, &request(Op::Remove, ALICE, None, None)).status, Status::Ok);
    enroll(&mut s, ALICE, "580264");
    assert_eq!(verify(&mut s, ALICE, "580264"), Status::Ok);

    fs::set_permissions(state(&tpm), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(service(&tpm).is_err());
}

#[test]
fn a_block_ends_by_itself_and_the_next_one_is_longer() {
    let (tpm, mut s) = start(200);
    enroll(&mut s, ALICE, "493817");
    let file = state(&tpm).join("1000.fails");
    let until = || u64::from_be_bytes(fs::read(&file).unwrap()[8..].try_into().unwrap());
    let now = || std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs();
    for minutes in [5, 10, 20] {
        for _ in 0..MAX_FAILURES {
            assert_eq!(verify(&mut s, ALICE, "000000"), Status::WrongPin);
        }
        assert_eq!(verify(&mut s, ALICE, "493817"), Status::Blocked);
        assert_eq!(
            s.handle(ALICE, &request(Op::Status, ALICE, None, None)).status,
            Status::Blocked
        );
        assert!((minutes * 60 - 5..=minutes * 60).contains(&(until() - now())), "{minutes}");
        // Let the time pass.
        let mut record = fs::read(&file).unwrap();
        record[8..].copy_from_slice(&(now() - 1).to_be_bytes());
        fs::write(&file, record).unwrap();
        // Moving the clock is not enough: the daemon has one of its own.
        assert_eq!(verify(&mut s, ALICE, "493817"), Status::Blocked);
        let mut record = fs::read(&file).unwrap();
        record[8..].copy_from_slice(&(now() - 1).to_be_bytes());
        fs::write(&file, record).unwrap();
        s = service(&tpm).unwrap();
        assert_eq!(s.handle(ALICE, &request(Op::Status, ALICE, None, None)).status, Status::Ok);
    }
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Ok);
    assert!(!file.exists());
}

#[test]
fn every_block_ends_whatever_happened_before() {
    let (tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    let file = state(&tpm).join(format!("{ALICE}.fails"));
    let record = |failures: u32, until: u64| {
        [&failures.to_be_bytes()[..], &1_u32.to_be_bytes(), &until.to_be_bytes()].concat()
    };
    let until = || u64::from_be_bytes(fs::read(&file).unwrap()[8..].try_into().unwrap());
    let now = || std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();

    // The daemon died during the fifth attempt.
    fs::write(&file, record(5, 0)).unwrap();
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Blocked);
    let end = until();
    assert!((now() + 500..=now() + 600).contains(&end));
    sleep(Duration::from_millis(1100));
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Blocked);
    assert_eq!(until(), end, "the block began again");

    // The clock was years ahead, and the computer has restarted since.
    let mut s = service(&tpm).unwrap();
    fs::write(&file, record(0, now() + 100_000_000)).unwrap();
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::Blocked);
    assert!(until() <= now() + 24 * 60 * 60);
}

#[test]
fn another_tpm_gets_no_pin_until_root_removes_the_old_one() {
    let (tpm, mut s) = start(32);
    enroll(&mut s, ALICE, "493817");
    let other = Swtpm::start();
    let mut s = Service::new(state(&tpm), other.source(), Params::MINIMUM).unwrap();
    let set = request(Op::SetPin, ALICE, None, Some("580264"));
    assert_eq!(s.handle(0, &set).status, Status::WrongTpm);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::WrongTpm);

    assert_eq!(s.handle(0, &request(Op::Remove, ALICE, None, None)).status, Status::Ok);
    assert_eq!(verify(&mut s, ALICE, "493817"), Status::NotEnrolled);
    assert_eq!(s.handle(0, &set).status, Status::Ok);
    assert_eq!(verify(&mut s, ALICE, "580264"), Status::Ok);
}

#[test]
fn passkeys_go_through_the_socket_and_belong_to_one_user() {
    let me = my_uid();
    let (tpm, mut s) = start(32);
    enroll(&mut s, me, "493817");
    // Not even root signs for someone else.
    let create = |p| request(Op::PasskeyCreate, me, Some(p), None);
    for other in [0, me + 1] {
        assert_eq!(s.handle_passkey(other, &create("493817"), &[]).0.status, Status::Denied);
    }
    let daemon = Daemon::start(&tpm);
    let call = |req: &Request, data: &[u8]| {
        client::call_with_data(&daemon.socket, req, data, Duration::from_secs(4)).unwrap()
    };
    let (reply, data) = call(&create("111222"), &[]);
    assert_eq!((reply.status, reply.attempts_left, data.len()), (Status::WrongPin, 4, 0));
    let (reply, data) = call(&create("493817"), &[]);
    assert_eq!(reply.status, Status::Ok);
    let (point, blob) = data.split_at(64);

    let sign = |p| request(Op::PasskeySign, me, Some(p), None);
    let digest = [9; 32];
    let message = [&digest[..], blob].concat();
    let (reply, signature) = call(&sign("493817"), &message);
    assert_eq!(reply.status, Status::Ok);
    let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(&[&[4], point].concat()).unwrap();
    let signature = p256::ecdsa::Signature::from_slice(&signature).unwrap();
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    key.verify_prehash(&digest, &signature).unwrap();

    // Garbage in the place of the key, and wrong PINs, which count together.
    assert_eq!(call(&sign("493817"), &digest).0.status, Status::Invalid);
    let mut damaged = message.clone();
    *damaged.last_mut().unwrap() ^= 1;
    assert_ne!(call(&sign("493817"), &damaged).0.status, Status::Ok);
    for _ in 0..MAX_FAILURES {
        assert_eq!(call(&sign("111222"), &message).0.status, Status::WrongPin);
    }
    assert_eq!(call(&sign("493817"), &message).0.status, Status::Blocked);
    assert_eq!(daemon.verify(me, "493817").unwrap(), Status::Blocked);
}

/// With a script in the place of the window.
#[test]
fn the_settings_window_changes_the_pin() {
    let me = my_uid();
    let (tpm, mut s) = start(32);
    enroll(&mut s, me, "493817");
    let daemon = Daemon::start(&tpm);
    let (window, heard) = (tpm.dir.join("window"), tpm.dir.join("heard"));
    let script = r#"#!/bin/sh
exec 3>"$(dirname "$0")/heard"
read -r line; echo "$1 $line" >&3
for wish in "change 111222 580264" "change 493817 123456" "first 580264" "change 493817 580264" "off sudo" "off admin" "off kde" reset remove "admin-first 580264 580264" "admin-first 111222 716093" "admin-first 580264 716093" "admin-change 580264 716093" admin-reset admin-remove "forget 0a" "forget 0b" "check tr" "check en" "on login"; do
    echo "$wish"
    read -r line && echo "$line" >&3
    read -r line && echo "$line" >&3
done
"#;
    fs::write(&window, script).unwrap();
    fs::set_permissions(&window, fs::Permissions::from_mode(0o755)).unwrap();
    // Stands in for pkexec: does it, is not allowed to, fails.
    let (pkexec, asked) = (tpm.dir.join("pkexec"), tpm.dir.join("asked"));
    let script = r#"#!/bin/sh
echo "$*" >>"$(dirname "$0")/asked"
echo "words of the program"
case $3 in sudo) exit 0 ;; admin) exit 126 ;; *) exit 1 ;; esac
"#;
    fs::write(&pkexec, script).unwrap();
    fs::set_permissions(&pkexec, fs::Permissions::from_mode(0o755)).unwrap();
    let own = "/nonexistent".as_ref(); // must not be needed: a PIN is set
    // Stands in for setup.sh, and for the program that knows the passkeys.
    let (setup, passkey) = (tpm.dir.join("setup"), tpm.dir.join("passkey"));
    let script = r#"#!/bin/sh
echo "- $1 \"$LC_MESSAGES\""
echo "! second"
echo "words about the whole"
exit 1
"#;
    fs::write(&setup, script).unwrap();
    let script = r#"#!/bin/sh
case "$*" in "--list yes") echo '[{"id":"0a","site":"a.example","name":"\"x"}]' ;; "--delete 0a") ;; *) exit 1 ;; esac
"#;
    fs::write(&passkey, script).unwrap();
    for program in [&setup, &passkey] {
        fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (pkexec, setup) = (pkexec.as_path(), setup.as_path());
    let settings = Settings {
        own,
        window: &window,
        setup,
        passkey: &passkey,
        pkexec,
        socket: &daemon.socket,
        uid: me,
        guide: true,
    };
    settings.run().unwrap();
    let asked = fs::read_to_string(asked).unwrap();
    let own = format!("--uid {me}");
    let setup = setup.display();
    assert_eq!(
        asked,
        format!(
            "{setup} disable sudo\n{setup} disable admin\n{setup} disable kde\n\
             /nonexistent reset {own}\n/nonexistent remove {own}\n\
             /nonexistent set-pin --stdin {own} --admin\n\
             /nonexistent reset {own} --admin\n/nonexistent remove {own} --admin\n"
        )
    );

    let heard = fs::read_to_string(heard).unwrap();
    let lines: Vec<_> = heard.lines().collect();
    assert!(lines[0].starts_with(r#"--settings {"state":{"version":"#), "{heard}");
    assert!(lines[0].contains(r#","pin":"set","left":5,"#), "{heard}");
    assert!(lines[0].ends_with(r#""guide":true}}"#), "{heard}");
    assert!(
        lines[0].contains(r#""passkeys":[{"id":"0a","site":"a.example","name":"\"x"}]"#),
        "{heard}"
    );
    for language in ["tr_TR.UTF-8", "C"] {
        let check = format!(r#"{{"check":["- check \"{language}\"","! second"]}}"#);
        assert!(lines.contains(&check.as_str()), "{heard}");
    }
    let results: Vec<_> = lines.iter().filter(|l| l.contains("result")).copied().collect();
    let expected = [
        r#"{"result":"wrong","left":4}"#,
        r#"{"result":"weak","left":4}"#,
        r#"{"result":"failed","left":0}"#,
        r#"{"result":"ok","left":5}"#,
        // Nothing was really switched off, which shows where the PIN is in use.
        if lines[0].contains(r#""sudo""#) {
            r#"{"result":"refused","left":0}"#
        } else {
            r#"{"result":"ok","left":0}"#
        },
        r#"{"result":"cancelled","left":0}"#,
        r#"{"result":"refused","left":0}"#,
        r#"{"result":"failed","left":0}"#,
        r#"{"result":"failed","left":0}"#,
        r#"{"result":"same","left":0}"#,
        r#"{"result":"wrong","left":4}"#,
        r#"{"result":"failed","left":5}"#,
        r#"{"result":"failed","left":0}"#,
        r#"{"result":"failed","left":0}"#,
        r#"{"result":"failed","left":0}"#,
        r#"{"result":"ok","left":0}"#,
        r#"{"result":"failed","left":0}"#,
    ];
    assert_eq!(results, expected);
    assert!(!heard.contains("580264"), "a PIN came back");
    assert!(lines[0].contains(r#","second":"none","secondLeft":0,"#), "{heard}");
    assert_eq!(daemon.verify(me, "580264").unwrap(), Status::Ok);
    assert_eq!(daemon.verify(me, "493817").unwrap(), Status::WrongPin);
}

struct Daemon {
    child: Child,
    socket: PathBuf,
}

impl Daemon {
    fn start(tpm: &Swtpm) -> Self {
        let socket = tpm.dir.join("socket");
        let child = Command::new(env!("CARGO_BIN_EXE_linux-pin-tpmd"))
            .args(["--socket".as_ref(), socket.as_os_str()])
            .args(["--state".as_ref(), state(tpm).as_os_str()])
            .args(["--insecure-swtpm", &tpm.port.to_string(), "--stuck-after", "4"])
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while UnixStream::connect(&socket).is_err() {
            assert!(Instant::now() < deadline, "daemon did not start");
            sleep(Duration::from_millis(20));
        }
        Daemon { child, socket }
    }

    fn verify(&self, uid: u32, p: &str) -> std::io::Result<Status> {
        let req = request(Op::Verify, uid, Some(p), None);
        client::call(&self.socket, &req, Duration::from_secs(2)).map(|r| r.status)
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn my_uid() -> u32 {
    let uid = rustix::process::getuid().as_raw();
    assert_ne!(uid, 0, "run the tests as a normal user");
    uid
}

#[test]
fn socket_uses_the_real_uid_and_survives_bad_clients() {
    let me = my_uid();
    let (tpm, mut s) = start(32);
    enroll(&mut s, me, "493817");
    enroll(&mut s, me + 1, "493817");
    let daemon = Daemon::start(&tpm);
    assert_eq!(daemon.verify(me, "493817").unwrap(), Status::Ok);
    assert_eq!(daemon.verify(me + 1, "493817").unwrap(), Status::Denied);
    assert_eq!(daemon.verify(0, "493817").unwrap(), Status::Denied);

    let mut garbage = UnixStream::connect(&daemon.socket).unwrap();
    garbage.write_all(&[0xff; 32]).unwrap();
    let mut answer = Vec::new();
    garbage.read_to_end(&mut answer).unwrap();
    assert_eq!(answer, [Status::Invalid as u8, 0]);

    // A client that says nothing neither blocks others nor stays connected.
    let mut silent = UnixStream::connect(&daemon.socket).unwrap();
    let begin = Instant::now();
    assert_eq!(daemon.verify(me, "493817").unwrap(), Status::Ok);
    assert!(begin.elapsed() < Duration::from_secs(1));
    silent.read_to_end(&mut answer).unwrap();
    assert!(begin.elapsed() < Duration::from_secs(4));

    // One user cannot hold more than a few connections, and gets them back.
    let mut idle: Vec<_> = (0..4).map(|_| UnixStream::connect(&daemon.socket).unwrap()).collect();
    assert!(daemon.verify(me, "493817").is_err());
    for stream in &mut idle {
        stream.read_to_end(&mut answer).unwrap();
    }
    sleep(Duration::from_millis(100));
    assert_eq!(daemon.verify(me, "493817").unwrap(), Status::Ok);
}

#[test]
fn hung_tpm_times_out_and_stops_the_daemon() {
    let me = my_uid();
    let (tpm, mut s) = start(32);
    enroll(&mut s, me, "493817");
    let mut daemon = Daemon::start(&tpm);
    let signal = |name: &str| {
        let pid = tpm.child.id().to_string();
        assert!(Command::new("kill").args([name, pid.as_str()]).status().unwrap().success());
    };
    signal("-STOP");
    let begin = Instant::now();
    let error = daemon.verify(me, "493817").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(begin.elapsed() < Duration::from_secs(3));
    while daemon.child.try_wait().unwrap().is_none() {
        assert!(begin.elapsed() < Duration::from_secs(8), "daemon is still stuck");
        sleep(Duration::from_millis(100));
    }
    signal("-CONT");
    // What systemd does next.
    let daemon = Daemon::start(&tpm);
    assert_eq!(daemon.verify(me, "493817").unwrap(), Status::Ok);
}

#[test]
fn a_new_request_right_after_an_answer_is_not_refused() {
    let me = my_uid();
    let (tpm, _) = start(32);
    let daemon = Daemon::start(&tpm);
    // More callers than cores, so that the daemon's threads get delayed.
    // Three at a time stay within the limit of four connections.
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                for n in 0..1000 {
                    let req = request(Op::Status, me, None, None);
                    let reply = client::call(&daemon.socket, &req, Duration::from_secs(2));
                    assert!(reply.is_ok(), "request {n}: {reply:?}");
                }
            });
        }
    });
}
