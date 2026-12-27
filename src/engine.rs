use crate::{
    Error, KeyBlob, Passkey, Pin, Result, SealedSecret,
    blob::Kdf,
    pinkdf::{self, Params},
};
use p256::ecdsa::{Signature as P256Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use sha2::{Digest as _, Sha256};
use std::str::FromStr;
use tss_esapi::{
    Context, TctiNameConf,
    attributes::{ObjectAttributesBuilder, SessionAttributesBuilder},
    constants::{
        CapabilityType, PropertyTag, SessionType,
        tss::{
            TPM2_ALG_NULL, TPM2_ALG_SHA256, TPM2_CC_PolicySecret, TPM2_CC_Sign, TPM2_CC_Unseal,
            TPM2_RH_NULL, TPM2_ST_HASHCHECK,
        },
    },
    handles::{KeyHandle, ObjectHandle, SessionHandle},
    interface_types::{
        algorithm::{HashingAlgorithm, PublicAlgorithm},
        ecc::EccCurve,
        resource_handles::Hierarchy,
        session_handles::PolicySession,
    },
    structures::{
        Auth, CapabilityData, Digest, EccPoint, EccScheme, HashScheme, KeyedHashScheme, Private,
        Public, PublicBuilder, PublicEccParametersBuilder, PublicKeyedHashParameters,
        SensitiveData, Signature, SignatureScheme, SymmetricDefinition, SymmetricDefinitionObject,
    },
    traits::{Marshall, UnMarshall},
    tss2_esys::TPMT_TK_HASHCHECK,
    utils::create_unrestricted_signing_ecc_public,
};
use zeroize::Zeroizing;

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

    /// Creates a key for a website that works only with the PIN of `pin_key`.
    /// Returns its public point, x and y, as well.
    pub fn create_passkey(&mut self, pin_key: &KeyBlob) -> Result<(Passkey, [u8; 64])> {
        let policy = pin_policy(&pin_key.public);
        self.with_parent(Some(&pin_key.parent), |ctx, parent, _| {
            let key = ctx.create(parent, passkey_template(&policy)?, None, None, None, None)?;
            let point = point(&key.out_public).ok_or(Error::WrongTpm)?;
            let passkey = Passkey {
                public: key.out_public.marshall()?,
                private: key.out_private.value().to_vec(),
            };
            Ok((passkey, point))
        })
    }

    /// Signs with a website's key. The TPM itself insists on the PIN.
    pub fn sign_with_passkey(
        &mut self,
        uid: u32,
        pin_key: &KeyBlob,
        pin: &Pin,
        passkey: &Passkey,
        digest: &[u8; 32],
    ) -> Result<[u8; 64]> {
        self.sign_approved(uid, pin_key, pin, passkey, digest, digest)
    }

    /// `approved` is what the PIN stands for; `digest` is what the TPM is asked to
    /// sign. Only a test, playing someone on the way to the TPM, lets them differ.
    #[doc(hidden)]
    pub fn sign_approved(
        &mut self,
        uid: u32,
        pin_key: &KeyBlob,
        pin: &Pin,
        passkey: &Passkey,
        approved: &[u8; 32],
        digest: &[u8; 32],
    ) -> Result<[u8; 64]> {
        let (pin_public, pin_private) = pin_key.key()?;
        let public = Public::unmarshall(&passkey.public).map_err(|_| Error::BadKeyFile)?;
        let private =
            Private::try_from(passkey.private.as_slice()).map_err(|_| Error::BadKeyFile)?;
        let Public::Ecc { auth_policy, .. } = &public else {
            return Err(Error::BadKeyFile);
        };
        if auth_policy.value() != pin_policy(&pin_key.public) {
            return Err(Error::StalePasskey);
        }
        let expected = verifying_key(&public).ok_or(Error::BadKeyFile)?;
        let auth = auth(uid, pin, &pin_key.kdf)?;

        let signature = self.with_parent(Some(&pin_key.parent), |ctx, parent, _| {
            with_policy_session(ctx, |ctx, policy| {
                let approved = Digest::try_from(&signing(&passkey.public, approved)[..])?;
                satisfy_with_pin(ctx, policy, parent, (pin_public, pin_private), auth, approved)?;
                let key = ctx.load(parent, private, public)?;
                let result = ctx.execute_with_session(Some(policy.into()), |ctx| {
                    sign(ctx, key, Auth::default(), digest)
                });
                let flushed = ctx.flush_context(key.into());
                let signature = result?;
                flushed?;
                Ok(signature)
            })
        })?;
        if !is_valid(&expected, digest, &signature) {
            return Err(Error::WrongTpm);
        }
        let Signature::EcDsa(signature) = signature else {
            return Err(Error::WrongTpm);
        };
        join_numbers(signature.signature_r().value(), signature.signature_s().value())
            .ok_or(Error::WrongTpm)
    }

    /// Encrypts `secret` so that the TPM gives it back only for the PIN of
    /// `pin_key`. At most 128 bytes, a limit of the TPM.
    pub fn seal(&mut self, pin_key: &KeyBlob, secret: &[u8]) -> Result<SealedSecret> {
        let policy = pin_policy(&pin_key.public);
        let secret = SensitiveData::try_from(secret)?;
        // The session of `with_parent` encrypts the secret on its way to the TPM.
        self.with_parent(Some(&pin_key.parent), |ctx, parent, _| {
            let sealed =
                ctx.create(parent, secret_template(&policy)?, None, Some(secret), None, None)?;
            Ok(SealedSecret {
                public: sealed.out_public.marshall()?,
                private: sealed.out_private.value().to_vec(),
            })
        })
    }

    /// Decrypts what [`Engine::seal`] made. The TPM itself insists on the PIN.
    pub fn unseal(
        &mut self,
        uid: u32,
        pin_key: &KeyBlob,
        pin: &Pin,
        sealed: &SealedSecret,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let public = Public::unmarshall(&sealed.public).map_err(|_| Error::BadKeyFile)?;
        let private =
            Private::try_from(sealed.private.as_slice()).map_err(|_| Error::BadKeyFile)?;
        let (pin_public, pin_private) = pin_key.key()?;
        let auth = auth(uid, pin, &pin_key.kdf)?;
        self.with_parent(Some(&pin_key.parent), |ctx, parent, _| {
            with_policy_session(ctx, |ctx, policy| {
                satisfy_with_pin(
                    ctx,
                    policy,
                    parent,
                    (pin_public, pin_private),
                    auth,
                    unsealing(&sealed.public)?,
                )?;
                let object = ctx.load(parent, private, public)?;
                let result = unseal_encrypted(ctx, policy, object);
                let flushed = ctx.flush_context(object.into());
                let secret = result?;
                flushed?;
                Ok(secret)
            })
        })
    }

    /// For the tests: tries to read the secret the way a thief would.
    #[doc(hidden)]
    pub fn unseal_without_pin(&mut self, pin_key: &KeyBlob, sealed: &SealedSecret) -> Result<()> {
        let public = Public::unmarshall(&sealed.public)?;
        let private = Private::try_from(sealed.private.as_slice())?;
        self.with_parent(Some(&pin_key.parent), |ctx, parent, _| {
            let object = ctx.load(parent, private, public)?;
            let plain = ctx.unseal(object.into()).map_err(Error::from);
            let policy =
                with_policy_session(ctx, |ctx, policy| unseal_encrypted(ctx, policy, object));
            ctx.flush_context(object.into())?;
            plain.map(|_| ()).or(policy.map(|_| ()))
        })
    }

    /// For the tests: tries to use the key the way a thief would.
    #[doc(hidden)]
    pub fn sign_with_passkey_but_no_pin(&mut self, pin_key: &KeyBlob, key: &Passkey) -> Result<()> {
        let public = Public::unmarshall(&key.public)?;
        let private = Private::try_from(key.private.as_slice())?;
        self.with_parent(Some(&pin_key.parent), |ctx, parent, _| {
            let key = ctx.load(parent, private, public)?;
            let plain = sign(ctx, key, Auth::default(), &[7; 32]);
            let policy = with_policy_session(ctx, |ctx, policy| {
                ctx.execute_with_session(Some(policy.into()), |ctx| {
                    sign(ctx, key, Auth::default(), &[7; 32])
                })
            });
            ctx.flush_context(key.into())?;
            plain.or(policy).map(|_| ())
        })
    }

    pub fn lockout_status(&mut self) -> Result<LockoutStatus> {
        Ok(LockoutStatus {
            failed_attempts: self.property(PropertyTag::LockoutCounter)?,
            max_attempts: self.property(PropertyTag::MaxAuthFail)?,
            recovery_seconds: self.property(PropertyTag::LockoutInterval)?,
        })
    }

    /// The maker and firmware version, for bug reports. Nothing that identifies
    /// this one chip.
    pub fn chip(&mut self) -> Result<String> {
        let mut text = |tag| Ok::<_, Error>(printable(self.property(tag)?));
        let maker = text(PropertyTag::Manufacturer)?;
        let model = text(PropertyTag::VendorString1)? + &text(PropertyTag::VendorString2)?;
        let (high, low) = (
            self.property(PropertyTag::FirmwareVersion1)?,
            self.property(PropertyTag::FirmwareVersion2)?,
        );
        let (a, b, c, d) = (high >> 16, high & 0xffff, low >> 16, low & 0xffff);
        Ok(format!("{} {}, firmware {a}.{b}.{c}.{d}", maker.trim(), model.trim()))
    }

    // Not `Context::get_tpm_property`: it caches, and the counter changes.
    fn property(&mut self, tag: PropertyTag) -> Result<u32> {
        let (data, _) = self.ctx.get_capability(CapabilityType::TpmProperties, tag.into(), 1)?;
        if let CapabilityData::TpmProperties(list) = data {
            if let Some(found) = list.find(tag) {
                return Ok(found.value());
            }
        }
        Err(Error::Io(std::io::Error::other("the TPM did not report a property")))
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

fn with_policy_session<T>(
    ctx: &mut Context,
    f: impl FnOnce(&mut Context, PolicySession) -> Result<T>,
) -> Result<T> {
    let session = ctx
        .execute_without_session(|ctx| {
            ctx.start_auth_session(
                None,
                None,
                None,
                SessionType::Policy,
                SymmetricDefinition::AES_128_CFB,
                HashingAlgorithm::Sha256,
            )
        })?
        .ok_or_else(|| Error::Io(std::io::Error::other("TPM returned no session")))?;
    let result = PolicySession::try_from(session).map_err(Error::from).and_then(|p| f(ctx, p));
    let flushed = ctx.flush_context(ObjectHandle::from(SessionHandle::from(session)));
    let value = result?;
    flushed?;
    Ok(value)
}

/// Proves the PIN to `policy`, for the one command that `approved` names. The current
/// session keeps the PIN off the TPM bus.
fn satisfy_with_pin(
    ctx: &mut Context,
    policy: PolicySession,
    parent: KeyHandle,
    (public, private): (Public, Private),
    auth: Auth,
    approved: Digest,
) -> Result<()> {
    let key = ctx.load(parent, private, public)?;
    let result = ctx.tr_set_auth(key.into(), auth).and_then(|()| {
        ctx.policy_secret(
            policy,
            ObjectHandle::from(key).into(),
            Default::default(),
            approved,
            Default::default(),
            None,
        )
    });
    // At once: some TPMs have room for three keys only.
    let flushed = ctx.flush_context(key.into());
    result?;
    flushed?;
    Ok(())
}

/// The policy session authorizes; the salted one encrypts the answer, so that
/// the secret does not cross the TPM bus in clear text.
fn unseal_encrypted(
    ctx: &mut Context,
    policy: PolicySession,
    object: KeyHandle,
) -> Result<Zeroizing<Vec<u8>>> {
    let (Some(salted), ..) = ctx.sessions() else {
        return Err(Error::Io(std::io::Error::other("no session to encrypt the answer")));
    };
    // Unseal has no parameter that could be encrypted, and the TPM objects if asked.
    let (attributes, mask) =
        SessionAttributesBuilder::new().with_decrypt(false).with_encrypt(true).build();
    ctx.tr_sess_set_attributes(salted, attributes, mask)?;
    let result = ctx.execute_with_sessions((Some(policy.into()), Some(salted), None), |ctx| {
        ctx.unseal(object.into())
    });
    let (attributes, mask) =
        SessionAttributesBuilder::new().with_decrypt(true).with_encrypt(false).build();
    let restored = ctx.tr_sess_set_attributes(salted, attributes, mask);
    let secret = Zeroizing::new(result?.value().to_vec());
    restored?;
    Ok(secret)
}

/// "Whoever knows the auth value of this key": the digest that the TPM arrives
/// at after TPM2_PolicySecret with it. The key keeps its name when the PIN
/// changes, and loses it for good when root sets a new PIN.
fn pin_policy(pin_public: &[u8]) -> [u8; 32] {
    let update = Sha256::new()
        .chain_update([0; 32])
        .chain_update(TPM2_CC_PolicySecret.to_be_bytes())
        .chain_update(TPM2_ALG_SHA256.to_be_bytes())
        .chain_update(Sha256::digest(pin_public))
        .finalize();
    // A second round for the policy reference, which is empty.
    Sha256::digest(update).into()
}

/// Names one single command: TPM2_Sign with this key and this digest. That command
/// itself crosses the bus unprotected, but the approval with the PIN does not.
fn signing(public: &[u8], digest: &[u8; 32]) -> [u8; 32] {
    Sha256::new()
        .chain_update(TPM2_CC_Sign.to_be_bytes())
        // The key's name.
        .chain_update(TPM2_ALG_SHA256.to_be_bytes())
        .chain_update(Sha256::digest(public))
        // The parameters, as `sign` sends them.
        .chain_update((digest.len() as u16).to_be_bytes())
        .chain_update(digest)
        .chain_update(TPM2_ALG_NULL.to_be_bytes())
        .chain_update(TPM2_ST_HASHCHECK.to_be_bytes())
        .chain_update(TPM2_RH_NULL.to_be_bytes())
        .chain_update([0; 2])
        .finalize()
        .into()
}

/// The same for TPM2_Unseal, which has no parameters. It does not say that the answer
/// must be encrypted: someone who changes what crosses the bus could leave that out.
fn unsealing(public: &[u8]) -> Result<Digest> {
    let command = Sha256::new()
        .chain_update(TPM2_CC_Unseal.to_be_bytes())
        .chain_update(TPM2_ALG_SHA256.to_be_bytes())
        .chain_update(Sha256::digest(public))
        .finalize();
    Ok(Digest::try_from(&command[..])?)
}

/// Has no auth value of its own; the policy is the only way to use it.
fn passkey_template(policy: &[u8]) -> Result<Public> {
    let attributes = ObjectAttributesBuilder::new()
        .with_fixed_tpm(true)
        .with_fixed_parent(true)
        .with_sensitive_data_origin(true)
        .with_user_with_auth(false)
        .with_admin_with_policy(true)
        .with_sign_encrypt(true)
        .build()?;
    let scheme = EccScheme::EcDsa(HashScheme::new(HashingAlgorithm::Sha256));
    Ok(PublicBuilder::new()
        .with_public_algorithm(PublicAlgorithm::Ecc)
        .with_name_hashing_algorithm(HashingAlgorithm::Sha256)
        .with_object_attributes(attributes)
        .with_auth_policy(Digest::try_from(policy)?)
        .with_ecc_parameters(
            PublicEccParametersBuilder::new_unrestricted_signing_key(scheme, EccCurve::NistP256)
                .build()?,
        )
        .with_ecc_unique_identifier(EccPoint::default())
        .build()?)
}

/// Like [`passkey_template`], but holds data instead of a key.
fn secret_template(policy: &[u8]) -> Result<Public> {
    let attributes = ObjectAttributesBuilder::new()
        .with_fixed_tpm(true)
        .with_fixed_parent(true)
        .with_user_with_auth(false)
        .with_admin_with_policy(true)
        .build()?;
    Ok(PublicBuilder::new()
        .with_public_algorithm(PublicAlgorithm::KeyedHash)
        .with_name_hashing_algorithm(HashingAlgorithm::Sha256)
        .with_object_attributes(attributes)
        .with_auth_policy(Digest::try_from(policy)?)
        .with_keyed_hash_parameters(PublicKeyedHashParameters::new(KeyedHashScheme::Null))
        .with_keyed_hash_unique_identifier(Digest::default())
        .build()?)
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

fn join_numbers(a: &[u8], b: &[u8]) -> Option<[u8; 64]> {
    let mut out = [0; 64];
    out[..32].copy_from_slice(&pad(a)?);
    out[32..].copy_from_slice(&pad(b)?);
    Some(out)
}

fn point(public: &Public) -> Option<[u8; 64]> {
    let Public::Ecc { unique, .. } = public else {
        return None;
    };
    join_numbers(unique.x().value(), unique.y().value())
}

fn verifying_key(public: &Public) -> Option<VerifyingKey> {
    let mut uncompressed = vec![4];
    uncompressed.extend(point(public)?);
    VerifyingKey::from_sec1_bytes(&uncompressed).ok()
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

/// Four characters packed into a number. The TPM could send anything, and this
/// ends up in a terminal.
fn printable(packed: u32) -> String {
    packed.to_be_bytes().into_iter().filter(|b| (b' '..=b'~').contains(b)).map(char::from).collect()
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

    #[test]
    fn names_from_the_tpm_cannot_control_the_terminal() {
        assert_eq!(printable(u32::from_be_bytes(*b"IBM\0")), "IBM");
        assert_eq!(printable(u32::from_be_bytes(*b"\x1b[2J")), "[2J");
    }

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
