use crate::{Error, KeyBlob, Pin, Result};
use p256::ecdsa::{Signature as P256Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use std::str::FromStr;
use tss_esapi::{
    Context, TctiNameConf,
    attributes::{ObjectAttributesBuilder, SessionAttributesBuilder},
    constants::{CapabilityType, PropertyTag, SessionType, tss::{TPM2_RH_NULL, TPM2_ST_HASHCHECK}},
    handles::{KeyHandle, ObjectHandle, SessionHandle},
    interface_types::{
        algorithm::{HashingAlgorithm, PublicAlgorithm},
        ecc::EccCurve,
        resource_handles::Hierarchy,
    },
    structures::{
        Auth, CapabilityData, Digest, EccPoint, EccScheme, HashScheme, Private, Public, PublicBuilder,
        PublicEccParametersBuilder, Signature, SignatureScheme,
        SymmetricDefinition, SymmetricDefinitionObject,
    },
    traits::{Marshall, UnMarshall},
    tss2_esys::TPMT_TK_HASHCHECK,
    utils::create_unrestricted_signing_ecc_public,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockoutStatus {
    pub failed_attempts: u32,
    pub max_attempts: u32,
    /// Seconds until the TPM forgets one failure.
    pub recovery_seconds: u32,
}

pub struct Engine {
    ctx: Context,
}

impl Engine {
    /// Connects to `swtpm` on localhost. Its control channel must be `port + 1`.
    pub fn connect_swtpm(port: u16) -> Result<Self> {
        let tcti = TctiNameConf::from_str(&format!("swtpm:host=127.0.0.1,port={port}"))?;
        Ok(Engine { ctx: Context::new(tcti)? })
    }

    /// Creates a signing key whose auth value is the PIN.
    pub fn enroll(&mut self, pin: &Pin) -> Result<KeyBlob> {
        let auth = Auth::try_from(pin.as_bytes())?;
        self.with_parent(None, |ctx, parent, parent_public| {
            let public = create_unrestricted_signing_ecc_public(
                EccScheme::EcDsa(HashScheme::new(HashingAlgorithm::Sha256)),
                EccCurve::NistP256,
            )?;
            let key = ctx.create(parent, public, Some(auth), None, None, None)?;
            Ok(KeyBlob {
                parent: parent_public.to_vec(),
                public: key.out_public.marshall()?,
                private: key.out_private.value().to_vec(),
            })
        })
    }

    /// Succeeds only if the TPM signs a fresh random challenge with this PIN.
    ///
    /// Nothing the TPM merely claims is trusted: whoever sits between us and
    /// it, or in its place, could claim anything. We choose the challenge and
    /// check the signature against the enrolled key ourselves.
    pub fn verify(&mut self, blob: &KeyBlob, pin: &Pin) -> Result<()> {
        let auth = Auth::try_from(pin.as_bytes())?;
        let public = Public::unmarshall(&blob.public).map_err(|_| Error::BadKeyFile)?;
        let private = Private::try_from(blob.private.as_slice()).map_err(|_| Error::BadKeyFile)?;
        let enrolled = verifying_key(&public).ok_or(Error::BadKeyFile)?;
        let mut challenge = [0; 32];
        let filled = rustix::rand::getrandom(&mut challenge, rustix::rand::GetRandomFlags::empty())
            .map_err(std::io::Error::from)?;
        assert_eq!(filled, challenge.len());

        let signature = self.with_parent(Some(&blob.parent), |ctx, parent, _| {
            let key = ctx.load(parent, private, public)?;
            let result = sign(ctx, key, auth, &challenge);
            let flushed = ctx.flush_context(key.into());
            let signature = result?;
            flushed?;
            Ok(signature)
        })?;
        if is_valid(&enrolled, &challenge, &signature) { Ok(()) } else { Err(Error::WrongTpm) }
    }

    pub fn lockout_status(&mut self) -> Result<LockoutStatus> {
        Ok(LockoutStatus {
            failed_attempts: self.property(PropertyTag::LockoutCounter)?,
            max_attempts: self.property(PropertyTag::MaxAuthFail)?,
            recovery_seconds: self.property(PropertyTag::LockoutInterval)?,
        })
    }

    // Not `Context::get_tpm_property`: it caches, and the counter changes.
    fn property(&mut self, tag: PropertyTag) -> Result<u32> {
        let (data, _) = self.ctx.get_capability(CapabilityType::TpmProperties, tag.into(), 1)?;
        if let CapabilityData::TpmProperties(list) = data {
            if let Some(found) = list.find(tag) {
                return Ok(found.value());
            }
        }
        Err(Error::Io(std::io::Error::other("TPM did not report a lockout property")))
    }

    /// Runs `f` with the storage parent loaded and an HMAC session active.
    ///
    /// The session is salted with the parent key and encrypts the first command
    /// parameter, so the PIN never crosses the TPM bus in clear text. That only
    /// helps if the parent belongs to the real TPM, hence `expected`.
    fn with_parent<T>(
        &mut self,
        expected: Option<&[u8]>,
        f: impl FnOnce(&mut Context, KeyHandle, &[u8]) -> Result<T>,
    ) -> Result<T> {
        let ctx = &mut self.ctx;
        let template = parent_template()?;
        let created = ctx
            .execute_with_nullauth_session(|ctx| {
                ctx.create_primary(Hierarchy::Owner, template, None, None, None, None)
            })?;
        let parent = created.key_handle;
        let result = match created.out_public.marshall() {
            Ok(public) if expected.is_none_or(|e| e == public) => {
                with_session(ctx, parent, |ctx| f(ctx, parent, &public))
            }
            Ok(_) => Err(Error::WrongTpm),
            Err(e) => Err(e.into()),
        };
        let flushed = ctx.flush_context(parent.into());
        let value = result?;
        flushed?;
        Ok(value)
    }
}

fn with_session<T>(
    ctx: &mut Context,
    parent: KeyHandle,
    f: impl FnOnce(&mut Context) -> Result<T>,
) -> Result<T> {
    let session = ctx
        .start_auth_session(
            Some(parent),
            None,
            None,
            SessionType::Hmac,
            SymmetricDefinition::AES_128_CFB,
            HashingAlgorithm::Sha256,
        )?
        .ok_or_else(|| Error::Io(std::io::Error::other("TPM returned no session")))?;
    let (attributes, mask) = SessionAttributesBuilder::new().with_decrypt(true).build();
    let result = match ctx.tr_sess_set_attributes(session, attributes, mask) {
        Ok(()) => ctx.execute_with_session(Some(session), f),
        Err(e) => Err(e.into()),
    };
    let flushed = ctx.flush_context(ObjectHandle::from(SessionHandle::from(session)));
    let value = result?;
    flushed?;
    Ok(value)
}

fn sign(ctx: &mut Context, key: KeyHandle, auth: Auth, digest: &[u8]) -> Result<Signature> {
    ctx.tr_set_auth(key.into(), auth)?;
    let no_ticket = TPMT_TK_HASHCHECK {
        tag: TPM2_ST_HASHCHECK,
        hierarchy: TPM2_RH_NULL,
        digest: Default::default(),
    };
    let digest = Digest::try_from(digest)?;
    Ok(ctx.sign(key, digest, SignatureScheme::Null, no_ticket.try_into()?)?)
}

/// The TPM may drop leading zeros.
fn pad(number: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    out[32usize.checked_sub(number.len())?..].copy_from_slice(number);
    Some(out)
}

fn verifying_key(public: &Public) -> Option<VerifyingKey> {
    let Public::Ecc { unique, .. } = public else {
        return None;
    };
    let mut point = vec![4]; // uncompressed
    point.extend(pad(unique.x().value())?);
    point.extend(pad(unique.y().value())?);
    VerifyingKey::from_sec1_bytes(&point).ok()
}

fn is_valid(key: &VerifyingKey, digest: &[u8], signature: &Signature) -> bool {
    let Signature::EcDsa(signature) = signature else {
        return false;
    };
    let (Some(r), Some(s)) =
        (pad(signature.signature_r().value()), pad(signature.signature_s().value()))
    else {
        return false;
    };
    P256Signature::from_scalars(r, s).is_ok_and(|s| key.verify_prehash(digest, &s).is_ok())
}

/// Storage key derived from the owner seed: the same on every call.
fn parent_template() -> Result<Public> {
    let attributes = ObjectAttributesBuilder::new()
        .with_fixed_tpm(true)
        .with_fixed_parent(true)
        .with_sensitive_data_origin(true)
        .with_user_with_auth(true)
        .with_decrypt(true)
        .with_restricted(true)
        // Its auth is empty, so there is nothing to guess. The PIN key created
        // under it deliberately does NOT set this.
        .with_no_da(true)
        .build()?;
    Ok(PublicBuilder::new()
        .with_public_algorithm(PublicAlgorithm::Ecc)
        .with_name_hashing_algorithm(HashingAlgorithm::Sha256)
        .with_object_attributes(attributes)
        .with_ecc_parameters(
            PublicEccParametersBuilder::new_restricted_decryption_key(
                SymmetricDefinitionObject::AES_128_CFB,
                EccCurve::NistP256,
            )
            .build()?,
        )
        .with_ecc_unique_identifier(EccPoint::default())
        .build()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{SigningKey, signature::hazmat::PrehashSigner};
    use tss_esapi::structures::{EccParameter, EccSignature};

    fn as_tpm(signature: &P256Signature) -> Signature {
        let part = |n: &[u8]| {
            // Like a TPM that drops leading zeros.
            let start = n.iter().position(|b| *b != 0).unwrap();
            EccParameter::try_from(&n[start..]).unwrap()
        };
        let (r, s) = signature.split_bytes();
        Signature::EcDsa(EccSignature::create(HashingAlgorithm::Sha256, part(&r), part(&s)).unwrap())
    }

    /// A TPM in the middle can return any signature, but not one that counts.
    #[test]
    fn only_the_enrolled_key_over_this_challenge_counts() {
        let enrolled = SigningKey::from_slice(&[7; 32]).unwrap();
        let other = SigningKey::from_slice(&[8; 32]).unwrap();
        let public = *enrolled.verifying_key();
        let mut shortened = 0;
        for n in 0..=255 {
            let digest = [n; 32];
            let sign = |key: &SigningKey| as_tpm(&key.sign_prehash(&digest).unwrap());
            let good = sign(&enrolled);
            if let Signature::EcDsa(s) = &good {
                shortened += usize::from(s.signature_r().value().len() < 32);
            }
            assert!(is_valid(&public, &digest, &good));
            assert!(!is_valid(&public, &digest, &sign(&other)));
            assert!(!is_valid(&public, &[n ^ 1; 32], &good));
        }
        assert!(shortened > 0, "no signature exercised the padding");
    }
}
