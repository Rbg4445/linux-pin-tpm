use crate::{
    Engine, Error, KeyBlob, Op, Passkey, Pin, Reply, Request, Result, Status, TpmSource,
    notice::WrongPins,
    pinkdf::Params,
    pinlock::{PinLock, PinLockError},
    store::Store,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    time::{Duration, SystemTime},
};
use zeroize::Zeroizing;

/// Wrong PINs in a row that block a user.
pub const MAX_FAILURES: u8 = 5;
/// The first block. Each further one is twice as long, until the right PIN.
const FIRST_BLOCK_SECS: u64 = 5 * 60;
const LONGEST_BLOCK_SECS: u64 = 24 * 60 * 60;
/// What a TPM can encrypt as one piece.
const MAX_SECRET: usize = 128;
/// Small corrections of the clock are normal.
const CLOCK_TOLERANCE_SECS: u64 = 5;

pub struct Service {
    store: Store,
    tpm: TpmSource,
    params: Params,
    /// When blocks end that began while the daemon was running, by uid, on a clock
    /// that nobody can move.
    blocks: RefCell<HashMap<u32, Duration>>,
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
        let status = self.run(caller, req).unwrap_or_else(|e| {
            eprintln!("request {:?} for uid {} failed: {e}", req.op, req.uid);
            match e {
                Error::WrongTpm => Status::WrongTpm,
                _ => Status::Failed,
            }
        });
        let attempts_left = match status {
            // Nothing about an account is revealed to other users.
            Status::Denied => 0,
            _ => self.attempts_left(req.uid).unwrap_or(0),
        };
        Reply { status, attempts_left }
    }

    /// Not for root either: whoever asks is the one who gets told.
    fn wrong_pins(&mut self, caller: u32, uid: u32) -> Reply {
        if caller != uid {
            return Reply { status: Status::Denied, attempts_left: 0 };
        }
        let mut count = 0;
        let result = now().and_then(|now| self.note(uid, |w| count = w.take(now)));
        match result {
            Ok(()) => Reply { status: Status::Ok, attempts_left: count },
            Err(_) => Reply { status: Status::Failed, attempts_left: 0 },
        }
    }

    fn note(&self, uid: u32, change: impl FnOnce(&mut WrongPins)) -> Result<()> {
        let before = self.store.wrong_pins(uid)?;
        let mut wrong = before;
        change(&mut wrong);
        if wrong == before { Ok(()) } else { self.store.set_wrong_pins(uid, wrong) }
    }

    /// Requests about passkeys. Only the user's own, and that includes root:
    /// whoever sets PINs must not be able to sign in to websites as others.
    pub fn handle_passkey(&mut self, caller: u32, req: &Request, data: &[u8]) -> (Reply, Vec<u8>) {
        if caller != req.uid {
            return (Reply { status: Status::Denied, attempts_left: 0 }, Vec::new());
        }
        let (status, answer) = self.run_passkey(req, data).unwrap_or_else(|e| {
            eprintln!("request {:?} for uid {} failed: {e}", req.op, req.uid);
            let status = match e {
                Error::WrongTpm => Status::WrongTpm,
                Error::StalePasskey => Status::StalePasskey,
                Error::BadKeyFile => Status::Invalid,
                _ => Status::Failed,
            };
            (status, Vec::new())
        });
        (Reply { status, attempts_left: self.attempts_left(req.uid).unwrap_or(0) }, answer)
    }

    /// Every request that carries data.
    pub fn handle_with_data(
        &mut self,
        caller: u32,
        req: &Request,
        data: &[u8],
    ) -> (Reply, Zeroizing<Vec<u8>>) {
        if !matches!(req.op, Op::StorePassword | Op::Login) {
            let (reply, answer) = self.handle_passkey(caller, req, data);
            return (reply, answer.into());
        }
        // Not for the user: programs of theirs must not get at the password,
        // which is worth more than the PIN.
        if caller != 0 {
            return (Reply { status: Status::Denied, attempts_left: 0 }, Vec::new().into());
        }
        let result = match req.op {
            Op::Login => self.login(req),
            _ => self.store_password(req.uid, data).map(|status| (status, Vec::new().into())),
        };
        let (status, answer) = result.unwrap_or_else(|e| {
            eprintln!("request {:?} for uid {} failed: {e}", req.op, req.uid);
            let status = match e {
                Error::WrongTpm => Status::WrongTpm,
                _ => Status::Failed,
            };
            (status, Vec::new().into())
        });
        (Reply { status, attempts_left: self.attempts_left(req.uid).unwrap_or(0) }, answer)
    }

    fn store_password(&mut self, uid: u32, password: &[u8]) -> Result<Status> {
        let Some(key) = self.store.key(uid)? else {
            return Ok(Status::NotEnrolled);
        };
        if password.is_empty() || password.len() > MAX_SECRET {
            return Ok(Status::Invalid);
        }
        let sealed = self.engine()?.seal(&key, password)?;
        self.store.set_password(uid, Some(&sealed))?;
        eprintln!("stored the login password of uid {uid}, encrypted by the TPM");
        Ok(Status::Ok)
    }

    fn login(&mut self, req: &Request) -> Result<(Status, Zeroizing<Vec<u8>>)> {
        let nothing = || Zeroizing::new(Vec::new());
        let Some(key) = self.store.key(req.uid)? else {
            return Ok((Status::NotEnrolled, nothing()));
        };
        let status = self.check(req.uid, &key, req.pin.as_ref())?;
        let (Status::Ok, Some(pin)) = (status, &req.pin) else {
            return Ok((status, nothing()));
        };
        // The PIN was right. Trouble with the password must not undo that.
        let password = self.store.password(req.uid).and_then(|sealed| match sealed {
            Some(sealed) => self.engine()?.unseal(req.uid, &key, pin, &sealed),
            None => Ok(nothing()),
        });
        let password = password.unwrap_or_else(|e| {
            eprintln!("cannot decrypt the login password of uid {}: {e}", req.uid);
            nothing()
        });
        Ok((Status::Ok, password))
    }

    fn run_passkey(&mut self, req: &Request, data: &[u8]) -> Result<(Status, Vec<u8>)> {
        let Some(key) = self.store.key(req.uid)? else {
            return Ok((Status::NotEnrolled, Vec::new()));
        };
        // Counts wrong PINs, for passkeys and logins together.
        let status = self.check(req.uid, &key, req.pin.as_ref())?;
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

    fn run(&mut self, caller: u32, req: &Request) -> Result<Status> {
        let root = caller == 0;
        if !root
            && (caller != req.uid || matches!(req.op, Op::Reset | Op::Remove | Op::ForgetPassword))
        {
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
                let old = self.store.key(req.uid)?;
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
                    let status = self.check(req.uid, &old, Some(pin))?;
                    if status != Status::Ok {
                        return Ok(status);
                    }
                    self.engine()?.change_pin(req.uid, &old, pin, new_pin)?
                };
                if root {
                    // Encrypted for the old PIN key, so nobody can read it any more.
                    self.store.set_password(req.uid, None)?;
                }
                self.store.set_key(req.uid, &key)?;
                // The new PIN counts already, so this must not look like a failure.
                if let Err(e) = self.unblock(req.uid) {
                    eprintln!("cannot clear the attempts of uid {}: {e}", req.uid);
                }
                eprintln!("uid {caller} set the PIN of uid {}", req.uid);
                Ok(Status::Ok)
            }
            Op::PasskeyCreate | Op::PasskeySign | Op::WrongPins | Op::StorePassword | Op::Login => {
                Ok(Status::Invalid)
            }
            Op::ForgetPassword => {
                self.store.set_password(req.uid, None)?;
                Ok(Status::Ok)
            }
            Op::PasswordStatus => Ok(match self.store.password(req.uid)? {
                Some(_) => Status::Ok,
                None => Status::NotEnrolled,
            }),
            Op::Reset => {
                self.unblock(req.uid)?;
                Ok(Status::Ok)
            }
            Op::Remove => {
                self.store.remove(req.uid)?;
                self.blocks.borrow_mut().remove(&req.uid);
                eprintln!("uid {caller} removed the PIN of uid {}", req.uid);
                Ok(Status::Ok)
            }
            Op::Verify => match self.store.key(req.uid)? {
                Some(key) => self.check(req.uid, &key, req.pin.as_ref()),
                None => Ok(Status::NotEnrolled),
            },
            Op::Status => Ok(match self.store.key(req.uid)? {
                None => Status::NotEnrolled,
                Some(_) if self.lock(req.uid)?.check(req.uid, now()?).is_err() => Status::Blocked,
                Some(_) => Status::Ok,
            }),
        }
    }

    fn check(&mut self, uid: u32, key: &KeyBlob, pin: Option<&Pin>) -> Result<Status> {
        let Some(pin) = pin else {
            return Ok(Status::Invalid);
        };
        let mut lock = self.lock(uid)?;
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
        self.save(uid, &lock)?;
        let result = engine.verify(uid, key, pin);
        match &result {
            Ok(()) => lock.record_pin_success(uid),
            Err(Error::WrongPin) => {
                lock.settle_failed(uid, now()?);
            }
            // The TPM did not judge the PIN.
            Err(_) => lock.give_back(uid),
        }
        self.save(uid, &lock)?;
        let noted = now().and_then(|now| match &result {
            Ok(()) => self.note(uid, |w| w.right(now)),
            Err(Error::WrongPin) => self.note(uid, |w| w.wrong(now)),
            Err(_) => Ok(()),
        });
        // Only a message depends on it, so it must not stop a login.
        if let Err(e) = noted {
            eprintln!("cannot note the attempt of uid {uid}: {e}");
        }
        match result {
            Ok(()) => Ok(Status::Ok),
            Err(Error::WrongPin) => Ok(Status::WrongPin),
            Err(Error::LockedOut) => Ok(Status::TpmLocked),
            Err(e) => Err(e),
        }
    }

    fn attempts_left(&self, uid: u32) -> Result<u8> {
        let lock = self.lock(uid)?;
        if lock.check(uid, now()?).is_err() {
            return Ok(0);
        }
        let used = lock.records().first().map_or(0, |r| r.failures);
        Ok(u32::from(MAX_FAILURES).saturating_sub(used).try_into().unwrap_or(0))
    }

    /// Only this user's attempts; they are read anew for every request.
    fn lock(&self, uid: u32) -> Result<PinLock> {
        let Some(saved) = self.store.record(uid)? else {
            return Ok(PinLock::new(MAX_FAILURES.into(), FIRST_BLOCK_SECS, LONGEST_BLOCK_SECS));
        };
        let now = now()?;
        let mut record = saved.clone();
        // The clock was far ahead when the block began, and is right again.
        record.locked_until = record.locked_until.min(now.saturating_add(LONGEST_BLOCK_SECS));
        // Whoever answers the network time requests of the computer can move its clock.
        // The time since its start tells better when the block ends.
        if let Some(end) = self.blocks.borrow().get(&uid) {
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
            self.save(uid, &lock)?;
        }
        Ok(lock)
    }

    fn unblock(&self, uid: u32) -> Result<()> {
        self.blocks.borrow_mut().remove(&uid);
        self.store.set_record(uid, None)
    }

    fn save(&self, uid: u32, lock: &PinLock) -> Result<()> {
        let records = lock.records();
        let record = records.first();
        let left = record.map_or(0, |r| r.locked_until).saturating_sub(now()?);
        if left > 0 {
            self.blocks.borrow_mut().insert(uid, since_boot() + Duration::from_secs(left));
        } else {
            self.blocks.borrow_mut().remove(&uid);
        }
        self.store.set_record(uid, record)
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
