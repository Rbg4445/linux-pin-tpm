//! PIN engine tests. Need `swtpm` and `tpm2-tools`.

mod common;

use common::{Swtpm, pin};
use linux_pin_tpm::{Engine, Error, KeyBlob};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

const UID: u32 = 1000;

/// Sends wrong PINs until the TPM locks. Returns how many it answered.
fn lock_out(engine: &mut Engine, blob: &KeyBlob) -> u32 {
    for attempt in 0..100 {
        match engine.verify(UID, blob, &pin("999999")) {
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
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    engine.verify(UID, &blob, &pin("493817")).unwrap();
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 0);

    assert!(matches!(engine.verify(UID, &blob, &pin("493818")), Err(Error::WrongPin)));
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 1);
    engine.verify(UID, &blob, &pin("493817")).unwrap();
}

#[test]
fn chip_is_described_without_touching_the_counter() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let chip = engine.chip().unwrap();
    assert!(chip.starts_with("IBM ") && chip.contains(", firmware "), "{chip}");
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 0);
}

#[test]
fn repeated_use_does_not_leak_tpm_slots() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    tpm_max_tries(&tpm, &mut engine);
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    for _ in 0..10 {
        engine.verify(UID, &blob, &pin("493817")).unwrap();
        assert!(matches!(engine.verify(UID, &blob, &pin("000000")), Err(Error::WrongPin)));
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
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    let max = engine.lockout_status().unwrap().max_attempts;
    assert_eq!(lock_out(&mut engine, &blob), max);
    assert!(matches!(engine.verify(UID, &blob, &pin("493817")), Err(Error::LockedOut)));
    drop(engine);

    tpm.power_cycle();
    let mut engine = tpm.engine();
    assert!(matches!(engine.verify(UID, &blob, &pin("493817")), Err(Error::LockedOut)));
    drop(engine);

    tpm.dictionary_lockout(&["-c"]);
    tpm.engine().verify(UID, &blob, &pin("493817")).unwrap();
}

#[test]
fn lockout_ends_after_recovery_time() {
    let tpm = Swtpm::start();
    tpm.dictionary_lockout(&["-s", "-n", "3", "-t", "2", "-l", "2"]);
    let mut engine = tpm.engine();
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    lock_out(&mut engine, &blob);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match engine.verify(UID, &blob, &pin("493817")) {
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
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    // Refused before the PIN is used in any way.
    assert!(matches!(b.engine().verify(UID, &blob, &pin("493817")), Err(Error::WrongTpm)));

    let mut bytes = blob.to_bytes();
    let private_end = bytes.len() - 2 - 28;
    bytes[private_end - 1] ^= 1;
    let tampered = KeyBlob::from_bytes(&bytes).unwrap();
    assert!(engine.verify(UID, &tampered, &pin("493817")).is_err());
    engine.verify(UID, &blob, &pin("493817")).unwrap();
}

#[test]
fn no_damaged_key_file_is_accepted() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let bytes = engine.enroll(UID, &pin("493817"), None).unwrap().to_bytes();
    let mut wrong = 0;
    for i in 0..bytes.len() {
        let mut damaged = bytes.clone();
        damaged[i] ^= 1 << (i % 8);
        if let Ok(blob) = KeyBlob::from_bytes(&damaged) {
            match engine.verify(UID, &blob, &pin("493817")) {
                Ok(()) => panic!("byte {i} was accepted"),
                // The salt and the cost: to the TPM, these are another PIN.
                Err(Error::WrongPin) => {
                    wrong += 1;
                    drop(engine);
                    tpm.dictionary_lockout(&["-c"]);
                    engine = tpm.engine();
                }
                Err(_) => {}
            }
        }
    }
    assert!((16..28).contains(&wrong), "{wrong}");
    engine.verify(UID, &KeyBlob::from_bytes(&bytes).unwrap(), &pin("493817")).unwrap();
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 0);
}

#[test]
fn a_key_does_not_work_for_another_user() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    assert!(matches!(engine.verify(UID + 1, &blob, &pin("493817")), Err(Error::WrongPin)));
}

#[test]
fn a_new_pin_is_only_given_to_the_same_tpm() {
    let (a, b) = (Swtpm::start(), Swtpm::start());
    let blob = a.engine().enroll(UID, &pin("493817"), None).unwrap();
    let (old, new) = (pin("493817"), pin("580264"));
    // Something else took the place of the TPM since the old PIN was checked.
    assert!(matches!(b.engine().change_pin(UID, &blob, &old, &new), Err(Error::WrongTpm)));
    assert!(matches!(b.engine().enroll(UID, &new, Some(&blob)), Err(Error::WrongTpm)));

    let mut engine = a.engine();
    assert!(matches!(engine.change_pin(UID, &blob, &pin("000000"), &new), Err(Error::WrongPin)));
    let changed = engine.change_pin(UID, &blob, &old, &new).unwrap();
    engine.verify(UID, &changed, &new).unwrap();
    assert!(matches!(engine.verify(UID, &changed, &old), Err(Error::WrongPin)));
}

#[test]
fn a_passkey_works_only_with_its_pin() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    tpm_max_tries(&tpm, &mut engine);
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    let (passkey, _) = engine.create_passkey(&blob).unwrap();
    let digest = [7; 32];
    // More often than the TPM has slots.
    for _ in 0..5 {
        engine.sign_with_passkey(UID, &blob, &pin("493817"), &passkey, &digest).unwrap();
        let wrong = engine.sign_with_passkey(UID, &blob, &pin("493818"), &passkey, &digest);
        assert!(matches!(wrong, Err(Error::WrongPin)), "{wrong:?}");
    }
    assert_eq!(engine.lockout_status().unwrap().failed_attempts, 5);

    // Someone between us and the TPM cannot have something else signed.
    let swapped = engine.sign_approved(UID, &blob, &pin("493817"), &passkey, &[1; 32], &[2; 32]);
    assert!(swapped.is_err());
    // The user's own change of the PIN keeps the passkey.
    let changed = engine.change_pin(UID, &blob, &pin("493817"), &pin("580264")).unwrap();
    engine.sign_with_passkey(UID, &changed, &pin("580264"), &passkey, &digest).unwrap();

    // A PIN from root does not, or root could sign in to websites as the user.
    let fresh = engine.enroll(UID, &pin("580264"), Some(&changed)).unwrap();
    let stale = engine.sign_with_passkey(UID, &fresh, &pin("580264"), &passkey, &digest);
    assert!(matches!(stale, Err(Error::StalePasskey)), "{stale:?}");
}

/// Not even a program with the TPM device in hand gets around the PIN.
#[test]
fn the_tpm_itself_refuses_a_passkey_without_the_pin() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let blob = engine.enroll(UID, &pin("493817"), None).unwrap();
    let (passkey, _) = engine.create_passkey(&blob).unwrap();
    let refused = engine.sign_with_passkey_but_no_pin(&blob, &passkey);
    assert!(matches!(refused, Err(Error::Tpm(_))), "{refused:?}");
}

#[test]
fn a_sealed_password_needs_the_pin_and_dies_with_it() {
    let tpm = Swtpm::start();
    let mut engine = tpm.engine();
    let key = engine.enroll(1000, &pin("493817"), None).unwrap();
    let secret = [&b"correct horse"[..], &[0]].concat();
    let sealed = engine.seal(&key, &secret).unwrap();
    // Twice: the sessions must be left in order.
    for _ in 0..2 {
        assert_eq!(*engine.unseal(1000, &key, &pin("493817"), &sealed).unwrap(), secret);
    }
    assert!(!sealed.to_bytes().windows(7).any(|w| w == b"correct"));
    assert!(engine.unseal_without_pin(&key, &sealed).is_err());
    assert!(matches!(engine.unseal(1000, &key, &pin("716093"), &sealed), Err(Error::WrongPin)));
    // It is the user's PIN, stretched for that user only.
    assert!(engine.unseal(1001, &key, &pin("493817"), &sealed).is_err());

    // Changing the PIN keeps it, a new PIN key does not.
    let changed = engine.change_pin(1000, &key, &pin("493817"), &pin("580264")).unwrap();
    assert_eq!(*engine.unseal(1000, &changed, &pin("580264"), &sealed).unwrap(), secret);
    let other = engine.enroll(1000, &pin("580264"), Some(&changed)).unwrap();
    assert!(engine.unseal(1000, &other, &pin("580264"), &sealed).is_err());
    assert!(engine.verify(1000, &other, &pin("580264")).is_ok());

    // The most a TPM takes, and one more.
    let longest = [7; 128];
    let sealed = engine.seal(&other, &longest).unwrap();
    assert_eq!(*engine.unseal(1000, &other, &pin("580264"), &sealed).unwrap(), longest);
    assert!(engine.seal(&other, &[7; 129]).is_err());
}
