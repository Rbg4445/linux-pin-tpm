//! Runs against real `swtpm` processes, one per test, so tests can run in
//! parallel. Needs `swtpm` and `tpm2-tools`.

use linux_pin_tpm::{Engine, Error, KeyBlob, Pin};
use std::{
    fs,
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU16, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

static NEXT_PORT: AtomicU16 = AtomicU16::new(23210);

struct Swtpm {
    child: Child,
    port: u16,
    dir: PathBuf,
}

impl Swtpm {
    fn start() -> Self {
        let port = loop {
            let p = NEXT_PORT.fetch_add(2, Ordering::Relaxed);
            let free = |p| TcpListener::bind(("127.0.0.1", p)).is_ok();
            if free(p) && free(p + 1) {
                break p;
            }
        };
        let dir = std::env::temp_dir().join(format!("lpt-{}-{port}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let child = Self::spawn(port, &dir);
        Swtpm { child, port, dir }
    }

    fn spawn(port: u16, dir: &std::path::Path) -> Child {
        let child = Command::new("swtpm")
            .args(["socket", "--tpm2", "--flags", "not-need-init,startup-clear"])
            .args(["--tpmstate", &format!("dir={}", dir.display())])
            .args(["--server", &format!("type=tcp,port={port},bindaddr=127.0.0.1")])
            .args(["--ctrl", &format!("type=tcp,port={},bindaddr=127.0.0.1", port + 1)])
            .stdout(Stdio::null())
            .spawn()
            .expect("swtpm is installed");
        // A bind fails once swtpm listens; connecting would use up its client slot.
        let deadline = Instant::now() + Duration::from_secs(10);
        while TcpListener::bind(("127.0.0.1", port + 1)).is_ok()
            || TcpListener::bind(("127.0.0.1", port)).is_ok()
        {
            assert!(Instant::now() < deadline, "swtpm did not start");
            sleep(Duration::from_millis(20));
        }
        child
    }

    /// Power cut: no orderly TPM shutdown, same persistent state.
    fn power_cycle(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        self.child = Self::spawn(self.port, &self.dir);
    }

    fn engine(&self) -> Engine {
        Engine::connect_swtpm(self.port).unwrap()
    }

    fn dictionary_lockout(&self, args: &[&str]) {
        let status = Command::new("tpm2_dictionarylockout")
            .args(["-T", &format!("swtpm:host=127.0.0.1,port={}", self.port)])
            .args(args)
            .status()
            .expect("tpm2-tools is installed");
        assert!(status.success());
    }
}

impl Drop for Swtpm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn pin(s: &str) -> Pin {
    Pin::new(s.into()).unwrap()
}

/// Sends wrong PINs until the TPM locks. Returns how many it answered.
fn lock_out(engine: &mut Engine, blob: &KeyBlob) -> u32 {
    for attempt in 0..100 {
        match engine.verify(blob, &pin("999999")) {
            Err(Error::WrongPin) => {}
            Err(Error::LockedOut) => return attempt,
            other => panic!("unexpected result: {other:?}"),
        }
    }
    panic!("TPM never locked out");
}

#[test]
fn right_pin_passes_and_wrong_pin_is_counted() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let blob = engine.enroll(&pin("123456")).unwrap();
    engine.verify(&blob, &pin("123456")).unwrap();
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 0);

    assert!(matches!(engine.verify(&blob, &pin("123457")), Err(Error::WrongPin)));
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 1);
    engine.verify(&blob, &pin("123456")).unwrap();
}

#[test]
fn repeated_use_does_not_leak_tpm_slots() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    tpm_max_tries(&tpm, &mut engine);
    let blob = engine.enroll(&pin("123456")).unwrap();
    for _ in 0..10 {
        engine.verify(&blob, &pin("123456")).unwrap();
        assert!(matches!(engine.verify(&blob, &pin("000000")), Err(Error::WrongPin)));
    }
}

/// Raises the limit so failures in a test do not lock the TPM.
fn tpm_max_tries(tpm: &Swtpm, engine: &mut Engine) {
    // swtpm serves one client at a time, so let go of ours for a moment.
    drop(std::mem::replace(engine, disconnected(tpm)));
    fn disconnected(tpm: &Swtpm) -> Engine {
        tpm.dictionary_lockout(&["-s", "-n", "50", "-t", "1000", "-l", "1000"]);
        tpm.engine()
    }
}

#[test]
fn lockout_blocks_right_pin_and_survives_power_cycle() {
    let mut tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let blob = engine.enroll(&pin("123456")).unwrap();
    let max = engine.lockout_status().unwrap().max_attempts;
    assert_eq!(lock_out(&mut engine, &blob), max);
    assert!(matches!(engine.verify(&blob, &pin("123456")), Err(Error::LockedOut)));
    drop(engine);

    tpm.power_cycle();
    let mut engine = tpm.engine();
    assert!(matches!(engine.verify(&blob, &pin("123456")), Err(Error::LockedOut)));
    drop(engine);

    tpm.dictionary_lockout(&["-c"]);
    tpm.engine().verify(&blob, &pin("123456")).unwrap();
}

#[test]
fn lockout_ends_after_recovery_time() {
    let tpm = Swtpm::start();
    tpm.dictionary_lockout(&["-s", "-n", "3", "-t", "2", "-l", "2"]);
    let mut engine = tpm.engine();
    let blob = engine.enroll(&pin("123456")).unwrap();
    lock_out(&mut engine, &blob);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match engine.verify(&blob, &pin("123456")) {
            Ok(()) => break,
            Err(Error::LockedOut) if Instant::now() < deadline => sleep(Duration::from_millis(250)),
            other => panic!("did not recover: {other:?}"),
        }
    }
}

#[test]
fn key_is_useless_on_another_tpm_or_when_tampered() {
    let (a, b) = (Swtpm::start(), Swtpm::start());
    let mut engine = a.engine();
    let blob = engine.enroll(&pin("123456")).unwrap();
    assert!(b.engine().verify(&blob, &pin("123456")).is_err());

    let mut bytes = blob.to_bytes();
    *bytes.last_mut().unwrap() ^= 1;
    let tampered = KeyBlob::from_bytes(&bytes).unwrap();
    assert!(engine.verify(&tampered, &pin("123456")).is_err());
    engine.verify(&blob, &pin("123456")).unwrap();
}

#[test]
fn key_file_is_private_and_never_overwritten() {
    let tpm = Swtpm::start();
    let path = tpm.dir.join("user.pinkey");
    let blob = tpm.engine().enroll(&pin("123456")).unwrap();
    blob.save_new(&path).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(KeyBlob::load(&path).unwrap(), blob);
    assert!(matches!(blob.save_new(&path), Err(Error::Io(_))));
}
