use crate::{
    Error, KeyBlob, Pin, Result,
    blob::Kdf,
    pinkdf::{self, Params},
};
use p256::ecdsa::{Signature as P256Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use std::str::FromStr;
use tss_esapi::{
    Context, TctiNameConf,
    attributes::{ObjectAttributesBuilder, SessionAttributesBuilder},
    constants::{
        CapabilityType, PropertyTag, SessionType,
        tss::{TPM2_RH_NULL, TPM2_ST_HASHCHECK},
    },
    handles::{KeyHandle, ObjectHandle, SessionHandle},
    interface_types::{
        algorithm::{HashingAlgorithm, PublicAlgorithm},
        ecc::EccCurve,
        resource_handles::Hierarchy,
    },
    structures::{
        Auth, CapabilityData, Digest, EccPoint, EccScheme, HashScheme, Private, Public,
        PublicBuilder, PublicEccParametersBuilder, Signature, SignatureScheme, SymmetricDefinition,
        SymmetricDefinitionObject,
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

/// Where the TPM is.
#[derive(Debug, Clone)]
pub enum TpmSource {
    /// A TPM device, normally `/dev/tpmrm0`. Only root and the group of the
    /// device can reach it.
    Device(String),
    /// The `swtpm` simulator on localhost, with its control channel at the
    /// next port. For tests only: any local program can talk to it, copy its
    /// secrets and take its place.
    InsecureSwtpm(u16),
}

pub struct Engine {
    ctx: Context,
    params: Params,
}

impl Engine {
    /// `params` is the cost of stretching new PINs.
    pub fn connect(source: &TpmSource, params: Params) -> Result<Self> {
        let tcti = match source {
            TpmSource::Device(path) => format!("device:{path}"),
            TpmSource::InsecureSwtpm(port) => format!("swtpm:host=127.0.0.1,port={port}"),
        };
        Ok(Engine { ctx: Context::new(TctiNameConf::from_str(&tcti)?)?, params })
    }

    /// Creates a signing key for the user `uid` whose auth value is the
    /// stretched PIN. `old` is the key it replaces: the new PIN is sent only to
    /// the TPM that holds the old one.
    pub fn enroll(&mut self, uid: u32, pin: &Pin, old: Option<&KeyBlob>) -> Result<KeyBlob> {
        let kdf = self.new_kdf()?;
        let auth = auth(uid, pin, &kdf)?;
        self.with_parent(old.map(|o| o.parent.as_slice()), |ctx, parent, parent_public| {
            let public = create_unrestricted_signing_ecc_public(
                EccScheme::EcDsa(HashScheme::new(HashingAlgorithm::Sha256)),
                EccCurve::NistP256,
            )?;
            let key = ctx.create(parent, public, Some(auth), None, None, None)?;
            Ok(KeyBlob {
                parent: parent_public.to_vec(),
                public: key.out_public.marshall()?,
                private: key.out_private.value().to_vec(),
                kdf,
            })
        })
    }

    /// Gives the same key a new PIN. The TPM itself checks the old one.
    pub fn change_pin(
        &mut self,
        uid: u32,
        blob: &KeyBlob,
        old: &Pin,
        new: &Pin,
    ) -> Result<KeyBlob> {
        let kdf = self.new_kdf()?;
        let (old, new_auth) = (auth(uid, old, &blob.kdf)?, auth(uid, new, &kdf)?);
        let (public, private) = blob.key()?;
        let private = self.with_parent(Some(&blob.parent), |ctx, parent, _| {
            let key = ctx.load(parent, private, public)?;
            let result = ctx
                .tr_set_auth(key.into(), old)
                .and_then(|()| ctx.object_change_auth(key.into(), parent.into(), new_auth));
            let flushed = ctx.flush_context(key.into());
            let private = result?;
            flushed?;
            Ok(private)
        })?;
        let changed = KeyBlob { private: private.value().to_vec(), kdf, ..blob.clone() };
        // Do not replace a working key by one that nobody has seen working.
        self.verify(uid, &changed, new)?;
        Ok(changed)
    }

    fn new_kdf(&self) -> Result<Kdf> {
        Ok(Kdf { salt: random()?, params: self.params })
    }

    /// Succeeds only if the TPM signs a fresh random challenge with this PIN.
    ///
    /// Nothing the TPM merely claims is trusted: whoever sits between us and
    /// it, or in its place, could claim anything. We choose the challenge and
    /// check the signature against the enrolled key ourselves.
    pub fn verify(&mut self, uid: u32, blob: &KeyBlob, pin: &Pin) -> Result<()> {
        let (public, private) = blob.key()?;
        let auth = auth(uid, pin, &blob.kdf)?;
        let enrolled = verifying_key(&public).ok_or(Error::BadKeyFile)?;
        let challenge: [u8; 32] = random()?;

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
        let created = ctx.execute_with_nullauth_session(|ctx| {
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

impl KeyBlob {
    fn key(&self) -> Result<(Public, Private)> {
        let public = Public::unmarshall(&self.public).map_err(|_| Error::BadKeyFile)?;
        let private = Private::try_from(self.private.as_slice()).map_err(|_| Error::BadKeyFile)?;
        Ok((public, private))
    }
}

fn auth(uid: u32, pin: &Pin, kdf: &Kdf) -> Result<Auth> {
    let stretched = pinkdf::stretch(pin.as_bytes(), &kdf.salt, &kdf.params, uid)
        .map_err(|e| std::io::Error::other(format!("cannot stretch the PIN: {e:?}")))?;
    Ok(Auth::try_from(stretched.as_bytes().as_slice())?)
}

/// `N` is at most 256, for which the kernel never returns less.
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0; N];
    let filled = rustix::rand::getrandom(&mut out, rustix::rand::GetRandomFlags::empty())
        .map_err(std::io::Error::from)?;
    assert_eq!(filled, N);
    Ok(out)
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
        Signature::EcDsa(
            EccSignature::create(HashingAlgorithm::Sha256, part(&r), part(&s)).unwrap(),
        )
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
