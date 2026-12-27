//! CTAP 2.0: what a browser, or `ssh`, asks of a security key.

use crate::{
    dialog::{Account, Ask, Question, Refusal},
    keys::{KeyError, Keys},
    store::{Hex, Passkey, Store},
};
use ciborium::Value;
use linux_pin_tpm_proto::Pin;
use sha2::{Digest, Sha256};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const MAKE_CREDENTIAL: u8 = 1;
const GET_ASSERTION: u8 = 2;
const GET_INFO: u8 = 4;

const INVALID_COMMAND: u8 = 0x01;
const INVALID_PARAMETER: u8 = 0x02;
const INVALID_CBOR: u8 = 0x12;
const MISSING_PARAMETER: u8 = 0x14;
const CREDENTIAL_EXCLUDED: u8 = 0x19;
const UNSUPPORTED_ALGORITHM: u8 = 0x26;
const OPERATION_DENIED: u8 = 0x27;
const INVALID_OPTION: u8 = 0x2c;
const KEEPALIVE_CANCEL: u8 = 0x2d;
const NO_CREDENTIALS: u8 = 0x2e;
const USER_ACTION_TIMEOUT: u8 = 0x2f;
const PIN_AUTH_INVALID: u8 = 0x33;
const UV_BLOCKED: u8 = 0x3c;
const OTHER: u8 = 0x7f;

/// Names this kind of key. Chosen at random, once.
const AAGUID: [u8; 16] = *b"\x6e\x1f\x5c\x0a\x37\xd2\x4b\x8e\x9b\x41\xc3\x7a\x52\x0d\xe8\x64";
/// The kernel's queue holds 32 reports and drops the rest without a word, if a
/// browser writes faster than we read. This much always fits.
const MAX_MESSAGE: i64 = 1700;
const MAX_LIST: i64 = 16;
const ID_LEN: usize = 32;
const ES256: i64 = -7;

const AT_ONCE: Duration = Duration::from_millis(500);

const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const HAS_CREDENTIAL: u8 = 0x40;

type Reply = Result<Value, u8>;

pub struct Authenticator<K, A> {
    pub keys: K,
    pub ask: A,
    pub store: Store,
    /// The request that the user refused last, and when.
    refused: Mutex<Option<(Vec<u8>, Instant)>>,
}

impl<K: Keys, A: Ask> Authenticator<K, A> {
    pub fn new(keys: K, ask: A, store: Store) -> Self {
        Authenticator { keys, ask, store, refused: Mutex::default() }
    }

    /// Answers one request. Sets `cancel` from outside to end a dialog.
    pub fn answer(&self, message: &[u8], cancel: &AtomicBool) -> Vec<u8> {
        // Firefox takes a refusal for a finger that was not recognized, and sends
        // the same request again at once. Chromium gives up on nothing but a
        // refusal. So refuse first, and end a repetition without asking again.
        // The time tells it from "Try again" in Chromium, which takes a click.
        let refused = self.refused.lock().unwrap().take();
        if refused.is_some_and(|(r, when)| r == message && when.elapsed() < AT_ONCE) {
            return vec![KEEPALIVE_CANCEL];
        }
        let reply = match message.split_first() {
            Some((&GET_INFO, _)) => Ok(self.info()),
            Some((&MAKE_CREDENTIAL, data)) => parse(data).and_then(|r| self.create(&r, cancel)),
            Some((&GET_ASSERTION, data)) => parse(data).and_then(|r| self.sign_in(&r, cancel)),
            _ => Err(INVALID_COMMAND),
        };
        match reply {
            Ok(value) => {
                let mut out = vec![0];
                ciborium::into_writer(&value, &mut out).expect("writing to memory");
                out
            }
            Err(code) => {
                if code == OPERATION_DENIED {
                    *self.refused.lock().unwrap() = Some((message.to_vec(), Instant::now()));
                }
                vec![code]
            }
        }
    }

    fn info(&self) -> Value {
        let yes = |name: &str| (Value::from(name), Value::from(true));
        Value::Map(vec![
            entry(1, Value::Array(vec!["FIDO_2_0".into()])),
            entry(3, AAGUID.to_vec()),
            entry(
                4,
                Value::Map(vec![
                    yes("rk"),
                    yes("up"),
                    // Asks for the PIN itself, if there is one.
                    ("uv".into(), self.keys.has_pin().into()),
                    ("plat".into(), false.into()),
                ]),
            ),
            entry(5, MAX_MESSAGE),
            // Lets browsers send whole lists instead of probing one by one.
            entry(7, MAX_LIST),
            entry(8, ID_LEN as i64),
        ])
    }

    fn create(&self, request: &Value, cancel: &AtomicBool) -> Reply {
        let hash = client_data_hash(request, 1)?;
        let site = site(text(get(request, 2).and_then(|r| field(r, "id")))?)?;
        let user = get(request, 3).ok_or(MISSING_PARAMETER)?;
        let user_id = field(user, "id").and_then(Value::as_bytes).ok_or(MISSING_PARAMETER)?;
        if user_id.len() > 64 {
            return Err(INVALID_PARAMETER);
        }
        let user_name = label(field(user, "name"));
        let display_name = label(field(user, "displayName"));
        let algorithms = get(request, 4).and_then(Value::as_array).ok_or(MISSING_PARAMETER)?;
        let supported = |a: &Value| {
            field(a, "alg").and_then(integer) == Some(ES256)
                && field(a, "type").and_then(Value::as_text) == Some("public-key")
        };
        if !algorithms.iter().any(supported) {
            return Err(UNSUPPORTED_ALGORITHM);
        }
        check_options(get(request, 7), get(request, 8))?;

        let question = Question {
            create: true,
            site: site.clone(),
            accounts: vec![Account { name: user_name.clone(), display: display_name.clone() }],
        };
        let known = self.passkeys(&site)?;
        if known.iter().any(|p| listed(get(request, 5), &p.id.0)) {
            // Only after someone looked, so that a website cannot find out by itself.
            return Err(match self.ask.tell(&question, cancel, "exists") {
                Refusal::Seen => CREDENTIAL_EXCLUDED,
                other => code(other),
            });
        }
        // Only then may it take the place of an older one, says the protocol: a
        // website can want several for one account. For SSH all keys have the same
        // account, and the older one may be the way into another server.
        let replace = option(get(request, 7), "rk") == Some(true) && !site.starts_with(SSH);
        let mut made = None;
        let mut attempt = |_, pin: &Pin| {
            let key = self.keys.create(pin)?;
            let id = random().map_err(|_| KeyError::Other)?;
            let mut data = auth_data(&site, USER_PRESENT | USER_VERIFIED | HAS_CREDENTIAL);
            data.extend(AAGUID);
            data.extend((ID_LEN as u16).to_be_bytes());
            data.extend(id);
            data.extend(cose_key(&key.point));
            let passkey = Passkey {
                id: Hex(id.to_vec()),
                site: site.clone(),
                user_id: Hex(user_id.clone()),
                user_name: user_name.clone(),
                display_name: display_name.clone(),
                key: Hex(key.blob),
            };
            if cancel.load(Ordering::Relaxed) {
                // The website will not hear of this one, so the older one must stay.
                return Err(KeyError::Other);
            }
            self.store.add(passkey, replace).map_err(|e| {
                eprintln!("cannot save the passkey: {e}");
                KeyError::Other
            })?;
            made = Some(data);
            Ok(())
        };
        self.ask.ask(&question, cancel, &mut attempt).map_err(code)?;
        let _ = hash; // Without attestation there is nothing to sign.
        Ok(Value::Map(vec![
            entry(1, "none"),
            entry(2, made.ok_or(OTHER)?),
            entry(3, Value::Map(Vec::new())),
        ]))
    }

    fn sign_in(&self, request: &Value, cancel: &AtomicBool) -> Reply {
        let site = site(text(get(request, 1))?)?;
        let hash = client_data_hash(request, 2)?;
        if get(request, 6).is_some() {
            return Err(PIN_AUTH_INVALID);
        }
        let allowed = get(request, 3);
        let mut found = self.passkeys(&site)?;
        // An empty list means any.
        let narrowed = allowed.and_then(Value::as_array).is_some_and(|a| !a.is_empty());
        if narrowed {
            found.retain(|p| listed(allowed, &p.id.0));
        }
        // The latest first.
        found.reverse();
        let account =
            |p: &Passkey| Account { name: p.user_name.clone(), display: p.display_name.clone() };
        let question = Question {
            create: false,
            site: site.clone(),
            accounts: found.iter().map(account).collect(),
        };
        let Some(first) = found.first() else {
            return Err(NO_CREDENTIALS);
        };
        if option(get(request, 5), "up") == Some(false) {
            return Ok(probe_answer(first, &site));
        }
        let data = auth_data(&site, USER_PRESENT | USER_VERIFIED);
        let digest = Sha256::new().chain_update(&data).chain_update(hash).finalize().into();
        let mut signed = None;
        let mut attempt = |chosen: usize, pin: &Pin| {
            let passkey = found.get(chosen).ok_or(KeyError::Other)?;
            let signature = self.keys.sign(pin, &passkey.key.0, &digest)?;
            signed = Some((passkey.clone(), signature));
            Ok(())
        };
        self.ask.ask(&question, cancel, &mut attempt).map_err(code)?;
        let (passkey, signature) = signed.ok_or(OTHER)?;
        let user = Value::Map(vec![
            ("id".into(), Value::Bytes(passkey.user_id.0)),
            ("name".into(), passkey.user_name.into()),
            ("displayName".into(), passkey.display_name.into()),
        ]);
        let mut answer = vec![
            entry(1, descriptor(passkey.id)),
            entry(2, data),
            entry(3, der(&signature)),
            entry(4, user),
        ];
        if !narrowed {
            // The user chose the account here, so the browser need not ask again.
            answer.push(entry(6, true));
        }
        Ok(Value::Map(answer))
    }

    fn passkeys(&self, site: &str) -> Result<Vec<Passkey>, u8> {
        let mut all = self.store.load().map_err(|e| {
            eprintln!("cannot read the passkeys: {e}");
            OTHER
        })?;
        all.retain(|p| p.site == site);
        Ok(all)
    }
}

fn code(refusal: Refusal) -> u8 {
    match refusal {
        Refusal::Denied => OPERATION_DENIED,
        Refusal::Cancelled => KEEPALIVE_CANCEL,
        Refusal::TimedOut => USER_ACTION_TIMEOUT,
        Refusal::Blocked => UV_BLOCKED,
        Refusal::Failed | Refusal::Seen => OTHER,
    }
}

fn parse(data: &[u8]) -> Result<Value, u8> {
    let mut rest = data;
    // Requests are flat; deeper nesting only serves to use up the stack.
    let value: Value =
        ciborium::de::from_reader_with_recursion_limit(&mut rest, 8).map_err(|_| INVALID_CBOR)?;
    if rest.is_empty() && value.is_map() { Ok(value) } else { Err(INVALID_CBOR) }
}

fn get(map: &Value, key: i64) -> Option<&Value> {
    let entries = map.as_map()?;
    entries.iter().find(|(k, _)| integer(k) == Some(key)).map(|(_, v)| v)
}

fn field<'a>(map: &'a Value, key: &str) -> Option<&'a Value> {
    map.as_map()?.iter().find(|(k, _)| k.as_text() == Some(key)).map(|(_, v)| v)
}

fn integer(value: &Value) -> Option<i64> {
    value.as_integer()?.try_into().ok()
}

fn text(value: Option<&Value>) -> Result<&str, u8> {
    value.and_then(Value::as_text).ok_or(MISSING_PARAMETER)
}

/// How OpenSSH names itself. No website can: a domain has no colon.
pub const SSH: &str = "ssh:";

/// A domain name, which the browser checked, or OpenSSH's `ssh:NAME`, where the
/// name may be missing. Nothing else, since the user decides by what the window
/// shows.
fn site(name: &str) -> Result<String, u8> {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-._".contains(&b);
    let rest = name.strip_prefix(SSH).unwrap_or(name);
    if (1..=253).contains(&name.len()) && rest.bytes().all(plain) {
        Ok(name.to_owned())
    } else {
        Err(INVALID_PARAMETER)
    }
}

/// The website chose this text. It must not imitate parts of the window.
fn label(value: Option<&Value>) -> String {
    let text = value.and_then(Value::as_text).unwrap_or_default();
    let odd = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{ad}'
                    | '\u{61c}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{3164}'
                    | '\u{ffa0}'
                    | '\u{e0000}'..='\u{e007f}'
            )
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    text.chars().filter(|c| !odd(*c)).take(64).collect()
}

fn client_data_hash(request: &Value, key: i64) -> Result<[u8; 32], u8> {
    let hash = get(request, key).and_then(Value::as_bytes).ok_or(MISSING_PARAMETER)?;
    hash.as_slice().try_into().map_err(|_| INVALID_CBOR)
}

/// The PIN is always asked for, so only a request to skip that matters.
fn check_options(options: Option<&Value>, pin_auth: Option<&Value>) -> Result<(), u8> {
    if pin_auth.is_some() {
        return Err(PIN_AUTH_INVALID);
    }
    if option(options, "up") == Some(false) { Err(INVALID_OPTION) } else { Ok(()) }
}

fn option(options: Option<&Value>, name: &str) -> Option<bool> {
    field(options?, name)?.as_bool()
}

fn descriptor(id: Hex) -> Value {
    Value::Map(vec![("id".into(), id.0.into()), ("type".into(), "public-key".into())])
}

/// Browsers first ask, without bothering the user, whether a passkey from the
/// website's list is here. Only the id counts for them. The TPM signs nothing
/// without the PIN, so the signature is a dummy, and no website accepts it.
fn probe_answer(passkey: &Passkey, site: &str) -> Value {
    Value::Map(vec![
        entry(1, descriptor(passkey.id.clone())),
        entry(2, auth_data(site, 0)),
        entry(3, der(&[1; 64])),
    ])
}

fn listed(list: Option<&Value>, id: &[u8]) -> bool {
    let is_it = |c: &Value| field(c, "id").and_then(Value::as_bytes).is_some_and(|i| i == id);
    list.and_then(Value::as_array).is_some_and(|l| l.iter().any(is_it))
}

fn entry(key: i64, value: impl Into<Value>) -> (Value, Value) {
    (key.into(), value.into())
}

fn auth_data(site: &str, flags: u8) -> Vec<u8> {
    let mut data = Sha256::digest(site).to_vec();
    data.push(flags);
    data.extend([0; 4]); // No counter: the key cannot be copied anyway.
    data
}

fn cose_key(point: &[u8; 64]) -> Vec<u8> {
    let key = Value::Map(vec![
        entry(1, 2), // elliptic curve
        entry(3, ES256),
        entry(-1, 1), // P-256
        entry(-2, point[..32].to_vec()),
        entry(-3, point[32..].to_vec()),
    ]);
    let mut out = Vec::new();
    ciborium::into_writer(&key, &mut out).expect("writing to memory");
    out
}

fn der(signature: &[u8; 64]) -> Vec<u8> {
    let mut numbers = Vec::new();
    for number in signature.chunks(32) {
        let start = number.iter().position(|b| *b != 0).unwrap_or(31);
        let number = &number[start..];
        let sign = number[0] >> 7; // Keep it positive.
        numbers.extend([2, number.len() as u8 + sign]);
        numbers.extend(&[0][..sign.into()]);
        numbers.extend(number);
    }
    [&[0x30, numbers.len() as u8], &numbers[..]].concat()
}

fn random() -> std::io::Result<[u8; ID_LEN]> {
    let mut out = [0; ID_LEN];
    let filled = rustix::rand::getrandom(&mut out, rustix::rand::GetRandomFlags::empty())?;
    assert_eq!(filled, ID_LEN);
    Ok(out)
}

#[cfg(test)]
mod tests;
