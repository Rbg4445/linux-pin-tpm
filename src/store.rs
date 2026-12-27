//! Per-user files: `<uid>.pinkey`, `<uid>.fails`, `<uid>.wrong` and `<uid>.password`.

use crate::{Error, KeyBlob, Result, SealedSecret, notice::WrongPins, pinlock::Record};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
};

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

    pub fn key(&self, uid: u32) -> Result<Option<KeyBlob>> {
        match self.read(&format!("{uid}.pinkey"))? {
            Some(data) => Ok(Some(KeyBlob::from_bytes(&data)?)),
            None => Ok(None),
        }
    }

    /// Whether there is a key, readable or not. Fast.
    pub fn has_key(&self, uid: u32) -> bool {
        self.dir.join(format!("{uid}.pinkey")).exists()
    }

    pub fn set_key(&self, uid: u32, key: &KeyBlob) -> Result<()> {
        self.write(&format!("{uid}.pinkey"), &key.to_bytes(), true)
    }

    /// The login password, encrypted by the TPM.
    pub fn password(&self, uid: u32) -> Result<Option<SealedSecret>> {
        match self.read(&format!("{uid}.password"))? {
            Some(data) => Ok(Some(SealedSecret::from_bytes(&data)?)),
            None => Ok(None),
        }
    }

    pub fn set_password(&self, uid: u32, password: Option<&SealedSecret>) -> Result<()> {
        match password {
            Some(password) => self.write(&format!("{uid}.password"), &password.to_bytes(), true),
            None => self.delete(&format!("{uid}.password")),
        }
    }

    /// An unreadable record is an error, never a clean one.
    pub fn record(&self, uid: u32) -> Result<Option<Record>> {
        let Some(data) = self.read(&format!("{uid}.fails"))? else {
            return Ok(None);
        };
        let data: [u8; 16] = data.try_into().map_err(|_| Error::BadKeyFile)?;
        let part = |i: usize| u32::from_be_bytes(std::array::from_fn(|b| data[i + b]));
        Ok(Some(Record {
            uid,
            failures: part(0),
            lockouts: part(4),
            locked_until: u64::from(part(8)) << 32 | u64::from(part(12)),
        }))
    }

    /// Only synced when a block begins, since nobody waits for an answer then. On a
    /// busy disk it can take longer than a login may wait.
    /// The count still survives a crash of the daemon. After a power cut an
    /// older count may return, but the TPM's own counter is persistent.
    pub fn set_record(&self, uid: u32, record: Option<&Record>) -> Result<()> {
        let Some(r) = record else {
            return self.delete(&format!("{uid}.fails"));
        };
        let mut data = [r.failures.to_be_bytes(), r.lockouts.to_be_bytes()].concat();
        data.extend(r.locked_until.to_be_bytes());
        let begins = r.failures == 0 && r.locked_until > 0;
        self.write(&format!("{uid}.fails"), &data, begins)
    }

    /// Only for a message to the user, so an unreadable file counts as none.
    pub fn wrong_pins(&self, uid: u32) -> Result<WrongPins> {
        let data = self.read(&format!("{uid}.wrong"))?;
        Ok(data.and_then(|d| WrongPins::from_bytes(&d)).unwrap_or_default())
    }

    pub fn set_wrong_pins(&self, uid: u32, wrong: WrongPins) -> Result<()> {
        let name = format!("{uid}.wrong");
        if wrong.is_empty() {
            self.delete(&name)
        } else {
            self.write(&name, &wrong.to_bytes(), false)
        }
    }

    /// Forgets the user. The key goes first: without it the rest is harmless.
    pub fn remove(&self, uid: u32) -> Result<()> {
        self.delete(&format!("{uid}.pinkey"))?;
        self.delete(&format!("{uid}.password"))?;
        File::open(&self.dir)?.sync_all()?;
        self.delete(&format!("{uid}.wrong"))?;
        self.delete(&format!("{uid}.fails"))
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
