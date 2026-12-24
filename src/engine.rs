use crate::{Error, KeyBlob, Pin, Result};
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
        CapabilityData, EccPoint, EccScheme, HashScheme, Private, Public, PublicBuilder,
        PublicEccParametersBuilder, SignatureScheme, SymmetricDefinition,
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
        let auth = pin.to_auth()?;
        self.with_parent(|ctx, parent| {
            let public = create_unrestricted_signing_ecc_public(
                EccScheme::EcDsa(HashScheme::new(HashingAlgorithm::Sha256)),
                EccCurve::NistP256,
            )?;
            let key = ctx.create(parent, public, Some(auth), None, None, None)?;
            Ok(KeyBlob {
                public: key.out_public.marshall()?,
                private: key.out_private.value().to_vec(),
            })
        })
    }

    /// Succeeds only if the TPM signs a fresh random challenge with this PIN.
    pub fn verify(&mut self, blob: &KeyBlob, pin: &Pin) -> Result<()> {
        let auth = pin.to_auth()?;
        let public = Public::unmarshall(&blob.public).map_err(|_| Error::BadKeyFile)?;
        let private = Private::try_from(blob.private.as_slice()).map_err(|_| Error::BadKeyFile)?;
        self.with_parent(|ctx, parent| {
            let key = ctx.load(parent, private, public)?;
            let result = sign_challenge(ctx, key, auth);
            let flushed = ctx.flush_context(key.into());
            result?;
            Ok(flushed?)
        })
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
    /// parameter, so the PIN never crosses the TPM bus in clear text.
    fn with_parent<T>(
        &mut self,
        f: impl FnOnce(&mut Context, KeyHandle) -> Result<T>,
    ) -> Result<T> {
        let ctx = &mut self.ctx;
        let template = parent_template()?;
        let parent = ctx
            .execute_with_nullauth_session(|ctx| {
                ctx.create_primary(Hierarchy::Owner, template, None, None, None, None)
            })?
            .key_handle;
        let result = with_session(ctx, parent, f);
        let flushed = ctx.flush_context(parent.into());
        let value = result?;
        flushed?;
        Ok(value)
    }
}

fn with_session<T>(
    ctx: &mut Context,
    parent: KeyHandle,
    f: impl FnOnce(&mut Context, KeyHandle) -> Result<T>,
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
        Ok(()) => ctx.execute_with_session(Some(session), |ctx| f(ctx, parent)),
        Err(e) => Err(e.into()),
    };
    let flushed = ctx.flush_context(ObjectHandle::from(SessionHandle::from(session)));
    let value = result?;
    flushed?;
    Ok(value)
}

fn sign_challenge(
    ctx: &mut Context,
    key: KeyHandle,
    auth: tss_esapi::structures::Auth,
) -> Result<()> {
    ctx.tr_set_auth(key.into(), auth)?;
    let challenge = ctx.execute_without_session(|ctx| ctx.get_random(32))?;
    let challenge = tss_esapi::structures::Digest::try_from(challenge.value())?;
    let no_ticket = TPMT_TK_HASHCHECK {
        tag: TPM2_ST_HASHCHECK,
        hierarchy: TPM2_RH_NULL,
        digest: Default::default(),
    };
    let signature = ctx.sign(key, challenge.clone(), SignatureScheme::Null, no_ticket.try_into()?)?;
    ctx.execute_without_session(|ctx| ctx.verify_signature(key, challenge, signature))?;
    Ok(())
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
