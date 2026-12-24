//! PIN engine tests. Need `swtpm` and `tpm2-tools`.

mod common;

use common::{Swtpm, pin};
use linux_pin_tpm::{Engine, Error, KeyBlob};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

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
    let blob = engine.enroll(&pin("493817")).unwrap();
    engine.verify(&blob, &pin("493817")).unwrap();
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 0);

    assert!(matches!(engine.verify(&blob, &pin("493818")), Err(Error::WrongPin)));
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 1);
    engine.verify(&blob, &pin("493817")).unwrap();
}

#[test]
fn repeated_use_does_not_leak_tpm_slots() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    tpm_max_tries(&tpm, &mut engine);
    let blob = engine.enroll(&pin("493817")).unwrap();
    for _ in 0..10 {
        engine.verify(&blob, &pin("493817")).unwrap();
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
    let blob = engine.enroll(&pin("493817")).unwrap();
    let max = engine.lockout_status().unwrap().max_attempts;
    assert_eq!(lock_out(&mut engine, &blob), max);
    assert!(matches!(engine.verify(&blob, &pin("493817")), Err(Error::LockedOut)));
    drop(engine);

    tpm.power_cycle();
    let mut engine = tpm.engine();
    assert!(matches!(engine.verify(&blob, &pin("493817")), Err(Error::LockedOut)));
    drop(engine);

    tpm.dictionary_lockout(&["-c"]);
    tpm.engine().verify(&blob, &pin("493817")).unwrap();
}

#[test]
fn lockout_ends_after_recovery_time() {
    let tpm = Swtpm::start();
    tpm.dictionary_lockout(&["-s", "-n", "3", "-t", "2", "-l", "2"]);
    let mut engine = tpm.engine();
    let blob = engine.enroll(&pin("493817")).unwrap();
    lock_out(&mut engine, &blob);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match engine.verify(&blob, &pin("493817")) {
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
    let blob = engine.enroll(&pin("493817")).unwrap();
    // Refused before the PIN is used in any way.
    assert!(matches!(b.engine().verify(&blob, &pin("493817")), Err(Error::WrongTpm)));

    let mut bytes = blob.to_bytes();
    *bytes.last_mut().unwrap() ^= 1;
    let tampered = KeyBlob::from_bytes(&bytes).unwrap();
    assert!(engine.verify(&tampered, &pin("493817")).is_err());
    engine.verify(&blob, &pin("493817")).unwrap();
}
