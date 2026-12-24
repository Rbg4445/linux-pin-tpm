//! Per-user files: `<uid>.pinkey` and `<uid>.fails`.

use crate::{Error, KeyBlob, Result};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
};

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

    pub fn set_key(&self, uid: u32, key: &KeyBlob) -> Result<()> {
        self.write(&format!("{uid}.pinkey"), &key.to_bytes(), true)
    }

    /// An unreadable counter is an error, never zero.
    pub fn failures(&self, uid: u32) -> Result<u8> {
        match self.read(&format!("{uid}.fails"))?.as_deref() {
            None => Ok(0),
            Some([n]) => Ok(*n),
            Some(_) => Err(Error::BadKeyFile),
        }
    }

    /// Not synced: on a busy disk that can take longer than a login may wait.
    /// The count still survives a crash of the daemon. After a power cut an
    /// older count may return, but the TPM's own counter is persistent.
    pub fn set_failures(&self, uid: u32, n: u8) -> Result<()> {
        self.write(&format!("{uid}.fails"), &[n], false)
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
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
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
