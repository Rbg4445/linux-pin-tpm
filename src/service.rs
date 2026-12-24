use crate::{Engine, Error, KeyBlob, Op, Pin, Reply, Request, Result, Status, store::Store};
use std::path::PathBuf;

/// Consecutive wrong PINs a user gets before only root can unblock them.
///
/// There is no timed unblocking: the normal password keeps working, and
/// software running as the user must not get to guess forever.
pub const MAX_FAILURES: u8 = 5;

pub struct Service {
    store: Store,
    swtpm_port: u16,
}

impl Service {
    pub fn new(state_dir: PathBuf, swtpm_port: u16) -> Result<Self> {
        Ok(Service { store: Store::open(state_dir)?, swtpm_port })
    }

    /// `caller` must come from the kernel, not from the request.
    pub fn handle(&mut self, caller: u32, req: &Request) -> Reply {
        let status = self.run(caller, req).unwrap_or_else(|e| {
            eprintln!("request {:?} for uid {} failed: {e}", req.op, req.uid);
            Status::Failed
        });
        let attempts_left = match status {
            // Nothing about an account is revealed to other users.
            Status::Denied => 0,
            _ => self
                .store
                .failures(req.uid)
                .map_or(0, |n| MAX_FAILURES.saturating_sub(n)),
        };
        Reply { status, attempts_left }
    }

    fn run(&mut self, caller: u32, req: &Request) -> Result<Status> {
        let root = caller == 0;
        if !root && (caller != req.uid || req.op == Op::Reset) {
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
                if !root {
                    // The first PIN needs root, which means the real password.
                    let Some(key) = self.store.key(req.uid)? else {
                        return Ok(Status::Denied);
                    };
                    let status = self.check(req.uid, &key, req.pin.as_ref())?;
                    if status != Status::Ok {
                        return Ok(status);
                    }
                }
                let key = self.engine()?.enroll(new_pin)?;
                self.store.set_key(req.uid, &key)?;
                self.store.set_failures(req.uid, 0)?;
                Ok(Status::Ok)
            }
            Op::Reset => {
                self.store.set_failures(req.uid, 0)?;
                Ok(Status::Ok)
            }
            Op::Verify => match self.store.key(req.uid)? {
                Some(key) => self.check(req.uid, &key, req.pin.as_ref()),
                None => Ok(Status::NotEnrolled),
            },
            Op::Status => Ok(match self.store.key(req.uid)? {
                None => Status::NotEnrolled,
                Some(_) if self.store.failures(req.uid)? >= MAX_FAILURES => Status::Blocked,
                Some(_) => Status::Ok,
            }),
        }
    }

    fn check(&mut self, uid: u32, key: &KeyBlob, pin: Option<&Pin>) -> Result<Status> {
        let Some(pin) = pin else {
            return Ok(Status::Invalid);
        };
        let failures = self.store.failures(uid)?;
        if failures >= MAX_FAILURES {
            return Ok(Status::Blocked);
        }
        let mut engine = self.engine()?;
        // The TPM's counter is shared with disk encryption PINs, for example.
        // Keep the last quarter of its attempts out of reach.
        let tpm = engine.lockout_status()?;
        let reserve = (tpm.max_attempts / 4).max(1);
        if tpm.failed_attempts >= tpm.max_attempts.saturating_sub(reserve) {
            return Ok(Status::TpmLocked);
        }
        // Counted first, so killing the daemon midway is not a free guess.
        self.store.set_failures(uid, failures + 1)?;
        match engine.verify(key, pin) {
            Ok(()) => {
                self.store.set_failures(uid, 0)?;
                Ok(Status::Ok)
            }
            Err(Error::WrongPin) => Ok(Status::WrongPin),
            Err(e) => {
                // The TPM did not judge the PIN.
                self.store.set_failures(uid, failures)?;
                match e {
                    Error::LockedOut => Ok(Status::TpmLocked),
                    e => Err(e),
                }
            }
        }
    }

    /// Connects per request, so a restarted TPM needs no special handling.
    fn engine(&self) -> Result<Engine> {
        Engine::connect_swtpm(self.swtpm_port)
    }
}
