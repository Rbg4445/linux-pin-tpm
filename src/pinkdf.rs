// SPDX-License-Identifier: LGPL-3.0-or-later
//
// From Linux Hello, https://github.com/LinuxHello/linux-hello
// (crates/linuxhello-agent/src/pinkdf.rs, commit e5080673f4a3),
// Copyright the Linux Hello contributors. Changed for linux-pin-tpm on
// 2026-12-24: PINs are digits here, so the Unicode
// normalisation is left out, as is the limit on parallel runs (the daemon
// handles one request at a time); the memory limit is lower.

//! Stretching a PIN before it reaches the TPM.
//!
//! In plain words: a PIN is short, and whatever sits between the daemon and the TPM should not see
//! it, or be able to guess it quickly. So the PIN is never given to the TPM as it is typed. It is run
//! through a deliberately slow function, Argon2id, together with a random salt that belongs to the
//! user. What comes out is 32 bytes, and that value is what the TPM is given as the authorisation of
//! the user's key.
//!
//! The user's uid goes in too, as Argon2's associated data (four bytes, big-endian), so that the
//! same PIN and salt give another value for another user. A key file copied over another user's then
//! does not open with the copier's PIN.
//!
//! The parameters travel with the key they were used for ([`Params`]), so they can be raised later
//! without breaking an existing key.

use argon2::{Algorithm, Argon2, AssociatedData, Block, ParamsBuilder, Version};
use zeroize::Zeroizing;

/// The bytes of the salt: random, one per user, kept with the user's root-key record.
pub const SALT_BYTES: usize = 16;

/// The bytes of the result: the length of a SHA-256 digest, the largest authorisation value a TPM
/// accepts for a key whose name algorithm is SHA-256.
pub const OUTPUT_BYTES: usize = 32;

/// The cost of stretching: Argon2id's memory in kibibytes, passes and lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// Memory in KiB.
    pub memory_kib: u32,
    /// Passes over the memory.
    pub passes: u32,
    /// Lanes (parallelism).
    pub lanes: u32,
}

impl Params {
    /// 64 MiB, 3 passes, 1 lane: about a tenth of a second on a laptop.
    pub const DEFAULT: Self = Self {
        memory_kib: 64 * 1024,
        passes: 3,
        lanes: 1,
    };

    /// The weakest parameters that are accepted at all: below these a record is refused rather
    /// than trusted, so that a damaged or forged record cannot make the stretching trivial.
    pub const MINIMUM: Self = Self {
        memory_kib: 16 * 1024,
        passes: 2,
        lanes: 1,
    };

    /// The most that is accepted: above these a record is refused too, so that a forged record
    /// cannot make the daemon allocate gigabytes or compute for minutes.
    pub const MAXIMUM: Self = Self {
        memory_kib: 128 * 1024,
        passes: 16,
        lanes: 8,
    };

    /// Whether the parameters are between [`Params::MINIMUM`] and [`Params::MAXIMUM`].
    pub fn acceptable(&self) -> bool {
        let (min, max) = (Self::MINIMUM, Self::MAXIMUM);
        (min.memory_kib..=max.memory_kib).contains(&self.memory_kib)
            && (min.passes..=max.passes).contains(&self.passes)
            && (min.lanes..=max.lanes).contains(&self.lanes)
    }
}

/// Why a PIN could not be stretched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KdfError {
    /// The parameters are outside [`Params::MINIMUM`] and [`Params::MAXIMUM`].
    BadParams,
    /// Argon2 refused the input or could not allocate its memory.
    Failed,
}

/// The stretched PIN: what the TPM is given as an authorisation value. It is wiped on drop and
/// has no `Debug`.
pub struct Stretched(Zeroizing<[u8; OUTPUT_BYTES]>);

impl Stretched {
    /// The 32 bytes.
    pub fn as_bytes(&self) -> &[u8; OUTPUT_BYTES] {
        &self.0
    }
}

/// Stretches `pin` for the user `uid` with `salt` and `params`: Argon2id with the uid as its
/// associated data, 32 bytes out.
///
/// # Errors
///
/// [`KdfError`] for parameters outside the accepted range, or an Argon2 failure.
pub fn stretch(
    pin: &[u8],
    salt: &[u8; SALT_BYTES],
    params: &Params,
    uid: u32,
) -> Result<Stretched, KdfError> {
    if !params.acceptable() {
        return Err(KdfError::BadParams);
    }
    let argon_params = ParamsBuilder::new()
        .m_cost(params.memory_kib)
        .t_cost(params.passes)
        .p_cost(params.lanes)
        .output_len(OUTPUT_BYTES)
        .data(AssociatedData::new(&uid.to_be_bytes()).map_err(|_| KdfError::Failed)?)
        .build()
        .map_err(|_| KdfError::BadParams)?;
    // The memory of the stretching is ours, not the library's: argon2 frees its own blocks without
    // wiping them, and they hold values derived from the PIN. These are wiped when `memory` is
    // dropped, on every path.
    let blocks = argon_params.block_count();
    let mut memory: Zeroizing<Vec<Block>> = Zeroizing::new(Vec::new());
    memory
        .try_reserve_exact(blocks)
        .map_err(|_| KdfError::Failed)?;
    memory.resize(blocks, Block::default());
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let mut out = Zeroizing::new([0_u8; OUTPUT_BYTES]);
    argon
        .hash_password_into_with_memory(pin, salt, &mut *out, &mut *memory)
        .map_err(|_| KdfError::Failed)?;
    Ok(Stretched(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A salt of the bytes 0 to 15.
    fn salt() -> [u8; SALT_BYTES] {
        std::array::from_fn(|i| u8::try_from(i).expect("a small index"))
    }

    /// Fast enough for a test: the smallest accepted parameters.
    const FAST: Params = Params::MINIMUM;

    const UID: u32 = 1000;

    #[test]
    fn the_same_pin_stretched_for_another_user_is_another_value() {
        let mine = stretch(b"1234", &salt(), &FAST, UID).unwrap();
        for other in [0, UID + 1, u32::from_be_bytes(UID.to_le_bytes()), u32::MAX] {
            let theirs = stretch(b"1234", &salt(), &FAST, other).unwrap();
            assert_ne!(mine.as_bytes(), theirs.as_bytes(), "uid {other}");
        }
    }

    #[test]
    fn another_pin_salt_or_parameters_give_another_result() {
        let base = stretch(b"1234", &salt(), &FAST, UID).unwrap();
        let other_pin = stretch(b"1235", &salt(), &FAST, UID).unwrap();
        let mut changed = salt();
        changed[15] ^= 1;
        let other_salt = stretch(b"1234", &changed, &FAST, UID).unwrap();
        let more = Params {
            passes: FAST.passes + 1,
            ..FAST
        };
        let other_params = stretch(b"1234", &salt(), &more, UID).unwrap();
        for other in [other_pin, other_salt, other_params] {
            assert_ne!(base.as_bytes(), other.as_bytes());
        }
    }

    /// A result that is pinned, so that a change of the algorithm or the way the parameters are used
    /// cannot go unnoticed: every key in the field would stop opening.
    #[test]
    fn the_result_for_a_known_input_does_not_change() {
        let got = stretch(b"1234", &salt(), &FAST, UID).unwrap();
        let hex: String = got.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex, "77bee1da69640bd9674a13bc48eae9f3a7e7a3e4ec89cae99b234d6148bd1972",
            "the stretched PIN changed"
        );
    }

    #[test]
    fn parameters_outside_the_accepted_range_are_refused_before_any_work() {
        for params in [
            Params { memory_kib: Params::MINIMUM.memory_kib - 1, ..FAST },
            Params { memory_kib: Params::MAXIMUM.memory_kib + 1, ..FAST },
            Params { passes: 1, ..FAST },
            Params { passes: Params::MAXIMUM.passes + 1, ..FAST },
            Params { lanes: 0, ..FAST },
            Params { lanes: Params::MAXIMUM.lanes + 1, ..FAST },
        ] {
            assert_eq!(
                stretch(b"1234", &salt(), &params, UID).err(),
                Some(KdfError::BadParams)
            );
        }
        assert!(Params::DEFAULT.acceptable());
    }
}
