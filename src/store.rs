//! Per-user files: `<uid>.pinkey`, `<uid>.fails` and `<uid>.wrong`, and the same with
//! `<uid>.admin` for the administrator PIN.

use crate::{Error, KeyBlob, Result, notice::WrongPins, pinlock::Record};
use std::{
    fmt,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
};

/// One of the PINs of a user. Each has a key and failed attempts of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Slot {
    pub uid: u32,
    /// The one that only counts for becoming administrator.
    pub admin: bool,
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}", self.uid, if self.admin { ".admin" } else { "" })
    }
}

#[derive(Clone)]
pub(crate) struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open(dir: PathBuf) -> Result<Self> {
        match DirBuilder::new().mode(0o700).create(&dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.into()),
            _ => {}
        }
        // Anyone who can write here can enroll their own PIN for any user.
        if fs::metadata(&dir)?.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "state directory must not be accessible to group or others",
            )
            .into());
        }
        Ok(Store { dir })
    }

    pub fn key(&self, slot: Slot) -> Result<Option<KeyBlob>> {
        match self.read(&format!("{slot}.pinkey"))? {
            Some(data) => Ok(Some(KeyBlob::from_bytes(&data)?)),
            None => Ok(None),
        }
    }

    /// Whether there is a key, readable or not. Fast.
    pub fn has_key(&self, uid: u32) -> bool {
        self.dir.join(format!("{uid}.pinkey")).exists()
    }

    pub fn set_key(&self, slot: Slot, key: &KeyBlob) -> Result<()> {
        self.write(&format!("{slot}.pinkey"), &key.to_bytes(), true)
    }

    /// An unreadable record is an error, never a clean one.
    pub fn record(&self, slot: Slot) -> Result<Option<Record>> {
        let Some(data) = self.read(&format!("{slot}.fails"))? else {
            return Ok(None);
        };
        let data: [u8; 16] = data.try_into().map_err(|_| Error::BadKeyFile)?;
        let part = |i: usize| u32::from_be_bytes(std::array::from_fn(|b| data[i + b]));
        Ok(Some(Record {
            uid: slot.uid,
            failures: part(0),
            lockouts: part(4),
            locked_until: u64::from(part(8)) << 32 | u64::from(part(12)),
        }))
    }

    /// Only synced when a block begins, since nobody waits for an answer then. On a
    /// busy disk it can take longer than a login may wait.
    /// The count still survives a crash of the daemon. After a power cut an
    /// older count may return, but the TPM's own counter is persistent.
    pub fn set_record(&self, slot: Slot, record: Option<&Record>) -> Result<()> {
        let Some(r) = record else {
            return self.delete(&format!("{slot}.fails"));
        };
        let mut data = [r.failures.to_be_bytes(), r.lockouts.to_be_bytes()].concat();
        data.extend(r.locked_until.to_be_bytes());
        let begins = r.failures == 0 && r.locked_until > 0;
        self.write(&format!("{slot}.fails"), &data, begins)
    }

    /// Only for a message to the user, so an unreadable file counts as none.
    pub fn wrong_pins(&self, slot: Slot) -> Result<WrongPins> {
        let data = self.read(&format!("{slot}.wrong"))?;
        Ok(data.and_then(|d| WrongPins::from_bytes(&d)).unwrap_or_default())
    }

    pub fn set_wrong_pins(&self, slot: Slot, wrong: WrongPins) -> Result<()> {
        let name = format!("{slot}.wrong");
        if wrong.is_empty() {
            self.delete(&name)
        } else {
            self.write(&name, &wrong.to_bytes(), false)
        }
    }

    /// Forgets the PIN, and with the normal one the whole user. The key goes first:
    /// without it the rest is harmless.
    pub fn remove(&self, slot: Slot) -> Result<()> {
        let Slot { uid, admin } = slot;
        self.delete(&format!("{slot}.pinkey"))?;
        if !admin {
            self.delete(&format!("{uid}.admin.pinkey"))?;
        }
        File::open(&self.dir)?.sync_all()?;
        if !admin {
            self.delete(&format!("{uid}.admin.wrong"))?;
            self.delete(&format!("{uid}.admin.fails"))?;
        }
        self.delete(&format!("{slot}.wrong"))?;
        self.delete(&format!("{slot}.fails"))
    }

    fn delete(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.dir.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match fs::read(self.dir.join(name)) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Replaces the file atomically. With `sync`, waits until it is on disk.
    fn write(&self, name: &str, data: &[u8], sync: bool) -> Result<()> {
        let tmp = self.dir.join(format!("{name}.tmp"));
        let mut file =
            OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        file.write_all(data)?;
        if sync {
            file.sync_all()?;
        }
        fs::rename(&tmp, self.dir.join(name))?;
        if sync {
            File::open(&self.dir)?.sync_all()?;
        }
        Ok(())
    }
}
