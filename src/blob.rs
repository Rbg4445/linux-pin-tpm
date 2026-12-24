use crate::{Error, Result};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

const MAGIC: &[u8; 4] = b"LPT1";

/// The TPM key as stored on disk. The private part is encrypted by the TPM.
///
/// Whoever can replace this file can enroll their own PIN, so it must only be
/// writable by the account that verifies PINs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBlob {
    pub(crate) public: Vec<u8>,
    pub(crate) private: Vec<u8>,
}

impl KeyBlob {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        for part in [&self.public, &self.private] {
            let len = u16::try_from(part.len()).expect("TPM structures fit in u16");
            out.extend(len.to_be_bytes());
            out.extend(part);
        }
        out
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        let mut rest = data.strip_prefix(MAGIC).ok_or(Error::BadKeyFile)?;
        let mut next = || -> Result<Vec<u8>> {
            let (len, tail) = rest.split_first_chunk::<2>().ok_or(Error::BadKeyFile)?;
            let (part, tail) = tail
                .split_at_checked(u16::from_be_bytes(*len).into())
                .ok_or(Error::BadKeyFile)?;
            rest = tail;
            Ok(part.to_vec())
        };
        let (public, private) = (next()?, next()?);
        if public.is_empty() || private.is_empty() || !rest.is_empty() {
            return Err(Error::BadKeyFile);
        }
        Ok(KeyBlob { public, private })
    }

    pub fn load(path: &Path) -> Result<Self> {
        Self::from_bytes(&fs::read(path)?)
    }

    /// Writes a new file with mode 0600. Never overwrites an existing one.
    pub fn save_new(&self, path: &Path) -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(&self.to_bytes())?;
        file.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects_every_truncation() {
        let blob = KeyBlob { public: vec![1, 2, 3], private: vec![4, 5] };
        let bytes = blob.to_bytes();
        assert_eq!(KeyBlob::from_bytes(&bytes).unwrap(), blob);
        for n in 0..bytes.len() {
            assert!(KeyBlob::from_bytes(&bytes[..n]).is_err(), "length {n}");
        }
        let mut longer = bytes;
        longer.push(0);
        assert!(KeyBlob::from_bytes(&longer).is_err());
    }
}
