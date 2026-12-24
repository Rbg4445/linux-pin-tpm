use crate::{
    Error, Result,
    pinkdf::{Params, SALT_BYTES},
};

const MAGIC: &[u8; 4] = b"LPT3";

/// The TPM key as stored on disk. The private part is encrypted by the TPM.
///
/// Whoever can replace this file can enroll their own PIN, so it must only be
/// writable by the account that verifies PINs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBlob {
    /// Public part of the TPM's storage key, to recognize the TPM.
    pub(crate) parent: Vec<u8>,
    pub(crate) public: Vec<u8>,
    pub(crate) private: Vec<u8>,
    /// How the PIN is turned into the key's auth value.
    pub(crate) kdf: Kdf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kdf {
    pub salt: [u8; SALT_BYTES],
    pub params: Params,
}

impl Kdf {
    fn to_bytes(&self) -> Vec<u8> {
        let Params { memory_kib, passes, lanes } = self.params;
        let mut out = self.salt.to_vec();
        out.extend([memory_kib, passes, lanes].iter().flat_map(|n| n.to_be_bytes()));
        out
    }

    fn from_bytes(data: &[u8]) -> Option<Self> {
        let (salt, rest) = data.split_first_chunk()?;
        let numbers: &[u8; 12] = rest.try_into().ok()?;
        let n = |i: usize| u32::from_be_bytes(std::array::from_fn(|b| numbers[4 * i + b]));
        let params = Params { memory_kib: n(0), passes: n(1), lanes: n(2) };
        params.acceptable().then_some(Kdf { salt: *salt, params })
    }
}

impl KeyBlob {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        for part in [&self.parent, &self.public, &self.private, &self.kdf.to_bytes()] {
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
        let (parent, public, private, kdf) = (next()?, next()?, next()?, next()?);
        if parent.is_empty() || public.is_empty() || private.is_empty() || !rest.is_empty() {
            return Err(Error::BadKeyFile);
        }
        let kdf = Kdf::from_bytes(&kdf).ok_or(Error::BadKeyFile)?;
        Ok(KeyBlob { parent, public, private, kdf })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects_every_truncation() {
        let kdf = Kdf { salt: [7; SALT_BYTES], params: Params::DEFAULT };
        let blob = KeyBlob { parent: vec![9], public: vec![1, 2, 3], private: vec![4, 5], kdf };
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
