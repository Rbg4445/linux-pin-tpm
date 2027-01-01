use crate::{
    Engine, Error, KeyBlob, Op, Passkey, Pin, Reply, Request, Result, Status, TpmSource,
    notice::WrongPins,
    pinkdf::Params,
    pinlock::{PinLock, PinLockError},
    store::{Slot, Store},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    time::{Duration, SystemTime},
};

/// Wrong PINs in a row that block a user.
pub const MAX_FAILURES: u8 = 5;
/// The first block. Each further one is twice as long, until the right PIN.
const FIRST_BLOCK_SECS: u64 = 5 * 60;
const LONGEST_BLOCK_SECS: u64 = 24 * 60 * 60;
/// Small corrections of the clock are normal.
const CLOCK_TOLERANCE_SECS: u64 = 5;

pub struct Service {
    store: Store,
    tpm: TpmSource,
    params: Params,
    /// When blocks end that began while the daemon was running, by PIN, on a clock
    /// that nobody can move.
    blocks: RefCell<HashMap<Slot, Duration>>,
}

impl Service {
    /// `params` is the cost of stretching new PINs.
    pub fn new(state_dir: PathBuf, tpm: TpmSource, params: Params) -> Result<Self> {
        Ok(Service { store: Store::open(state_dir)?, tpm, params, blocks: RefCell::default() })
    }

    pub(crate) fn store(&self) -> Store {
        self.store.clone()
    }

    /// `caller` must come from the kernel, not from the request.
    pub fn handle(&mut self, caller: u32, req: &Request) -> Reply {
        if req.op == Op::WrongPins {
            return self.wrong_pins(caller, req.uid);
        }
        let slot = Slot { uid: req.uid, admin: req.admin };
        let status = self.run(caller, slot, req).unwrap_or_else(|e| {
            eprintln!("request {:?} for uid {} failed: {e}", req.op, req.uid);
            match e {
                Error::WrongTpm => Status::WrongTpm,
                _ => Status::Failed,
            }
        });
        let attempts_left = match status {
            // Nothing about an account is revealed to other users.
            Status::Denied => 0,
            _ => self.attempts_left(slot).unwrap_or(0),
        };
        Reply { status, attempts_left }
    }

    /// Not for root either: whoever asks is the one who gets told.
    fn wrong_pins(&mut self, caller: u32, uid: u32) -> Reply {
        if caller != uid {
            return Reply { status: Status::Denied, attempts_left: 0 };
        }
        let mut count = 0_u8;
        let result = now().and_then(|now| {
            let mut take = |admin| {
                self.note(Slot { uid, admin }, |w| count = count.saturating_add(w.take(now)))
            };
            take(false)?;
            take(true)
        });
        match result {
            Ok(()) => Reply { status: Status::Ok, attempts_left: count },
            Err(_) => Reply { status: Status::Failed, attempts_left: 0 },
        }
    }

    /// Apart for each PIN: who knows only the normal one could otherwise hide guesses at
    /// the administrator PIN by entering it after them.
    fn note(&self, slot: Slot, change: impl FnOnce(&mut WrongPins)) -> Result<()> {
        let before = self.store.wrong_pins(slot)?;
        let mut wrong = before;
        change(&mut wrong);
        if wrong == before { Ok(()) } else { self.store.set_wrong_pins(slot, wrong) }
    }

    /// Requests about passkeys. Only the user's own, and that includes root:
    /// whoever sets PINs must not be able to sign in to websites as others.
    pub fn handle_passkey(&mut self, caller: u32, req: &Request, data: &[u8]) -> (Reply, Vec<u8>) {
        if caller != req.uid {
            return (Reply { status: Status::Denied, attempts_left: 0 }, Vec::new());
        }
        if req.admin {
            return (Reply { status: Status::Invalid, attempts_left: 0 }, Vec::new());
        }
        let slot = Slot { uid: req.uid, admin: false };
        let (status, answer) = self.run_passkey(slot, req, data).unwrap_or_else(|e| {
            eprintln!("request {:?} for uid {} failed: {e}", req.op, req.uid);
            let status = match e {
                Error::WrongTpm => Status::WrongTpm,
                Error::StalePasskey => Status::StalePasskey,
                Error::BadKeyFile => Status::Invalid,
                _ => Status::Failed,
            };
            (status, Vec::new())
        });
        (Reply { status, attempts_left: self.attempts_left(slot).unwrap_or(0) }, answer)
    }

    fn run_passkey(&mut self, slot: Slot, req: &Request, data: &[u8]) -> Result<(Status, Vec<u8>)> {
        let Some(key) = self.store.key(slot)? else {
            return Ok((Status::NotEnrolled, Vec::new()));
        };
        // Counts wrong PINs, for passkeys and logins together.
        let status = self.check(slot, &key, req.pin.as_ref())?;
        let (Status::Ok, Some(pin)) = (status, &req.pin) else {
            return Ok((status, Vec::new()));
        };
        match req.op {
            Op::PasskeyCreate if data.is_empty() => {
                let (passkey, point) = self.engine()?.create_passkey(&key)?;
                Ok((Status::Ok, [&point[..], &passkey.to_bytes()].concat()))
            }
            Op::PasskeySign => {
                let (digest, passkey) = data.split_first_chunk().ok_or(Error::BadKeyFile)?;
                let passkey = Passkey::from_bytes(passkey)?;
                let signature =
                    self.engine()?.sign_with_passkey(req.uid, &key, pin, &passkey, digest)?;
                Ok((Status::Ok, signature.to_vec()))
            }
            _ => Ok((Status::Invalid, Vec::new())),
        }
    }

    fn run(&mut self, caller: u32, slot: Slot, req: &Request) -> Result<Status> {
        let root = caller == 0;
        if !root && (caller != req.uid || matches!(req.op, Op::Reset | Op::Remove)) {
            return Ok(Status::Denied);
        }
        match req.op {
            Op::SetPin => {
                let Some(new_pin) = &req.new_pin else {
                    return Ok(Status::Invalid);
                };
                if new_pin.is_weak() {
                    return Ok(Status::WeakPin);
                }
                // A key that cannot be read cannot tell which TPM to trust with
                // the new PIN. Root must remove it first, for root's PINs too.
                let old = self.store.key(slot)?;
                if slot.admin && old.is_none() {
                    // The first one needs root, which until then the normal PIN may give,
                    // and the normal PIN itself to see that they differ: the same PIN twice would separate nothing.
                    if !root {
                        return Ok(Status::Denied);
                    }
                    let normal = Slot { admin: false, ..slot };
                    let Some(key) = self.store.key(normal)? else {
                        return Ok(Status::NotEnrolled);
                    };
                    let status = self.check(normal, &key, req.pin.as_ref())?;
                    if status != Status::Ok {
                        return Ok(status);
                    }
                    if req.pin.as_ref().is_some_and(|pin| pin.matches(new_pin)) {
                        return Ok(Status::SamePin);
                    }
                }
                let key = if root {
                    self.engine()?.enroll(req.uid, new_pin, old.as_ref())?
                } else {
                    // The first PIN needs root, which means the real password.
                    let Some(old) = old else {
                        return Ok(Status::Denied);
                    };
                    let Some(pin) = &req.pin else {
                        return Ok(Status::Invalid);
                    };
                    let status = self.check(slot, &old, Some(pin))?;
                    if status != Status::Ok {
                        return Ok(status);
                    }
                    self.engine()?.change_pin(req.uid, &old, pin, new_pin)?
                };
                self.store.set_key(slot, &key)?;
                // The new PIN counts already, so this must not look like a failure.
                if let Err(e) = self.unblock(slot) {
                    eprintln!("cannot clear the attempts of uid {slot}: {e}");
                }
                eprintln!("uid {caller} set the PIN of uid {slot}");
                Ok(Status::Ok)
            }
            Op::PasskeyCreate | Op::PasskeySign | Op::WrongPins => Ok(Status::Invalid),
            Op::Reset => {
                self.unblock(slot)?;
                Ok(Status::Ok)
            }
            Op::Remove => {
                self.store.remove(slot)?;
                self.blocks
                    .borrow_mut()
                    .retain(|s, _| *s != slot && (slot.admin || s.uid != slot.uid));
                eprintln!("uid {caller} removed the PIN of uid {slot}");
                Ok(Status::Ok)
            }
            Op::Verify => match self.store.key(slot)? {
                Some(key) => self.check(slot, &key, req.pin.as_ref()),
                None => Ok(Status::NotEnrolled),
            },
            Op::Status => Ok(match self.store.key(slot)? {
                None => Status::NotEnrolled,
                Some(_) if self.lock(slot)?.check(slot.uid, now()?).is_err() => Status::Blocked,
                Some(_) => Status::Ok,
            }),
        }
    }

    fn check(&mut self, slot: Slot, key: &KeyBlob, pin: Option<&Pin>) -> Result<Status> {
        let Some(pin) = pin else {
            return Ok(Status::Invalid);
        };
        let uid = slot.uid;
        let mut lock = self.lock(slot)?;
        match lock.reserve(uid, now()?) {
            Ok(()) => {}
            Err(PinLockError::BadRecords) => return Err(Error::BadKeyFile),
            Err(PinLockError::Locked { .. } | PinLockError::Busy) => return Ok(Status::Blocked),
        }
        let mut engine = self.engine()?;
        // The TPM's counter is shared by all users and with disk encryption
        // PINs, for example. Keep the last quarter of its attempts out of reach.
        let tpm = engine.lockout_status()?;
        let reserve = (tpm.max_attempts / 4).max(1);
        if tpm.failed_attempts >= tpm.max_attempts.saturating_sub(reserve) {
            return Ok(Status::TpmLocked);
        }
        // Counted first, so killing the daemon midway is not a free guess.
        self.save(slot, &lock)?;
        let result = engine.verify(uid, key, pin);
        match &result {
            Ok(()) => lock.record_pin_success(uid),
            Err(Error::WrongPin) => {
                lock.settle_failed(uid, now()?);
            }
            // The TPM did not judge the PIN.
            Err(_) => lock.give_back(uid),
        }
        self.save(slot, &lock)?;
        let noted = now().and_then(|now| match &result {
            Ok(()) => self.note(slot, |w| w.right(now)),
            Err(Error::WrongPin) => self.note(slot, |w| w.wrong(now)),
            Err(_) => Ok(()),
        });
        // Only a message depends on it, so it must not stop a login.
        if let Err(e) = noted {
            eprintln!("cannot note the attempt of uid {slot}: {e}");
        }
        match result {
            Ok(()) => Ok(Status::Ok),
            Err(Error::WrongPin) => Ok(Status::WrongPin),
            Err(Error::LockedOut) => Ok(Status::TpmLocked),
            Err(e) => Err(e),
        }
    }

    fn attempts_left(&self, slot: Slot) -> Result<u8> {
        let lock = self.lock(slot)?;
        if lock.check(slot.uid, now()?).is_err() {
            return Ok(0);
        }
        let used = lock.records().first().map_or(0, |r| r.failures);
        Ok(u32::from(MAX_FAILURES).saturating_sub(used).try_into().unwrap_or(0))
    }

    /// Only the attempts at this PIN; they are read anew for every request.
    fn lock(&self, slot: Slot) -> Result<PinLock> {
        let Some(saved) = self.store.record(slot)? else {
            return Ok(PinLock::new(MAX_FAILURES.into(), FIRST_BLOCK_SECS, LONGEST_BLOCK_SECS));
        };
        let now = now()?;
        let mut record = saved.clone();
        // The clock was far ahead when the block began, and is right again.
        record.locked_until = record.locked_until.min(now.saturating_add(LONGEST_BLOCK_SECS));
        // Whoever answers the network time requests of the computer can move its clock.
        // The time since its start tells better when the block ends.
        if let Some(end) = self.blocks.borrow().get(&slot) {
            let until = now + end.saturating_sub(since_boot()).as_secs();
            if record.locked_until.abs_diff(until) > CLOCK_TOLERANCE_SECS {
                record.locked_until = until;
            }
        }
        let max = MAX_FAILURES.into();
        let lock = PinLock::restore(max, FIRST_BLOCK_SECS, LONGEST_BLOCK_SECS, now, vec![record])
            .map_err(|_| Error::BadKeyFile)?;
        // If the daemon died during the fifth attempt, the block begins only here.
        // Unless saved, it would begin anew with every request and never end.
        if lock.records().first() != Some(&saved) {
            self.save(slot, &lock)?;
        }
        Ok(lock)
    }

    fn unblock(&self, slot: Slot) -> Result<()> {
        self.blocks.borrow_mut().remove(&slot);
        self.store.set_record(slot, None)
    }

    fn save(&self, slot: Slot, lock: &PinLock) -> Result<()> {
        let records = lock.records();
        let record = records.first();
        let left = record.map_or(0, |r| r.locked_until).saturating_sub(now()?);
        if left > 0 {
            self.blocks.borrow_mut().insert(slot, since_boot() + Duration::from_secs(left));
        } else {
            self.blocks.borrow_mut().remove(&slot);
        }
        self.store.set_record(slot, record)
    }

    /// Connects per request, so a restarted TPM needs no special handling.
    fn engine(&self) -> Result<Engine> {
        Engine::connect(&self.tpm, self.params)
    }
}

/// Also counts while the computer sleeps.
fn since_boot() -> Duration {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
    Duration::from_secs(now.tv_sec.try_into().unwrap_or(0))
}

/// Wall clock time, because blocks must outlast a reboot. Users cannot set it.
fn now() -> Result<u64> {
    Ok(SystemTime::UNIX_EPOCH.elapsed().map_err(std::io::Error::other)?.as_secs())
}
