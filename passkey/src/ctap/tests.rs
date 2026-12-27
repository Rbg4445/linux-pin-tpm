use super::*;
use crate::{dialog::Attempt, keys::NewKey};
use p256::ecdsa::{
    Signature, SigningKey, VerifyingKey,
    signature::hazmat::{PrehashSigner, PrehashVerifier},
};
use std::sync::Mutex;

struct FakeKeys;

impl Keys for FakeKeys {
    fn has_pin(&self) -> bool {
        true
    }

    fn create(&self, pin: &Pin) -> Result<NewKey, KeyError> {
        check(pin)?;
        let blob = random().unwrap().to_vec();
        let key = SigningKey::from_slice(&blob).unwrap();
        let point = key.verifying_key().to_encoded_point(false).as_bytes()[1..].try_into().unwrap();
        Ok(NewKey { point, blob })
    }

    fn sign(&self, pin: &Pin, blob: &[u8], digest: &[u8; 32]) -> Result<[u8; 64], KeyError> {
        check(pin)?;
        let signature: Signature =
            SigningKey::from_slice(blob).unwrap().sign_prehash(digest).unwrap();
        Ok(signature.to_bytes().into())
    }
}

fn check(pin: &Pin) -> Result<(), KeyError> {
    if pin.as_bytes() == b"493817" { Ok(()) } else { Err(KeyError::WrongPin(3)) }
}

/// Types these PINs, one after the other, for this account.
struct FakeUser {
    account: usize,
    pins: &'static [&'static str],
    seen: Mutex<Vec<Question>>,
}

impl Ask for FakeUser {
    fn ask(
        &self,
        question: &Question,
        _: &AtomicBool,
        attempt: &mut Attempt,
    ) -> Result<(), Refusal> {
        self.seen.lock().unwrap().push(question.clone());
        for pin in self.pins {
            if attempt(self.account, &Pin::new((*pin).into()).unwrap()).is_ok() {
                return Ok(());
            }
        }
        Err(Refusal::Denied)
    }

    fn tell(&self, question: &Question, _: &AtomicBool, _: &'static str) -> Refusal {
        self.seen.lock().unwrap().push(question.clone());
        if self.pins.is_empty() { Refusal::TimedOut } else { Refusal::Seen }
    }
}

type Key = Authenticator<FakeKeys, FakeUser>;

fn authenticator(name: &str) -> Key {
    let dir = std::env::temp_dir().join(format!("lpt-passkey-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ask = FakeUser { account: 0, pins: &["111222", "493817"], seen: Default::default() };
    Authenticator::new(FakeKeys, ask, Store::new(dir))
}

fn send(key: &Key, command: u8, request: Vec<(Value, Value)>) -> Result<Value, u8> {
    let mut message = vec![command];
    ciborium::into_writer(&Value::Map(request), &mut message).unwrap();
    let answer = key.answer(&message, &AtomicBool::new(false));
    if answer[0] != 0 { Err(answer[0]) } else { Ok(ciborium::from_reader(&answer[1..]).unwrap()) }
}

fn map(entries: &[(&str, Value)]) -> Value {
    Value::Map(entries.iter().map(|(k, v)| ((*k).into(), v.clone())).collect())
}

fn credential(id: &[u8]) -> Value {
    map(&[("id", id.to_vec().into()), ("type", "public-key".into())])
}

fn creation(site: &str, user: &str) -> Vec<(Value, Value)> {
    let user = [("id", user.as_bytes().to_vec().into()), ("name", user.into())];
    let algorithm = |n: i64| map(&[("alg", n.into()), ("type", "public-key".into())]);
    vec![
        entry(1, vec![1; 32]),
        entry(2, map(&[("id", site.into())])),
        entry(3, map(&user)),
        entry(4, Value::Array(vec![algorithm(-257), algorithm(ES256)])),
        entry(7, map(&[("rk", true.into())])),
    ]
}

/// Returns the new passkey's id and public key.
fn create(key: &Key, site: &str, user: &str) -> (Vec<u8>, VerifyingKey) {
    let answer = send(key, MAKE_CREDENTIAL, creation(site, user)).unwrap();
    let data = get(&answer, 2).unwrap().as_bytes().unwrap();
    assert_eq!(data[..32], Sha256::digest(site)[..]);
    assert_eq!(data[32], USER_PRESENT | USER_VERIFIED | HAS_CREDENTIAL);
    assert_eq!(data[53..55], [0, 32]);
    let cose: Value = ciborium::from_reader(&data[87..]).unwrap();
    let mut point = vec![4];
    point.extend(get(&cose, -2).unwrap().as_bytes().unwrap());
    point.extend(get(&cose, -3).unwrap().as_bytes().unwrap());
    (data[55..87].to_vec(), VerifyingKey::from_sec1_bytes(&point).unwrap())
}

fn sign_in(site: &str, allowed: &[&[u8]]) -> Vec<(Value, Value)> {
    let mut request = vec![entry(1, site), entry(2, vec![2; 32])];
    if !allowed.is_empty() {
        request.push(entry(3, Value::Array(allowed.iter().map(|i| credential(i)).collect())));
    }
    request
}

#[test]
fn a_passkey_signs_in_where_it_was_made_and_nowhere_else() {
    let key = authenticator("sites");
    let (id, public) = create(&key, "example.com", "ada");
    for allowed in [&[][..], &[&id[..]], &[&[9; 32][..], &id]] {
        let answer = send(&key, GET_ASSERTION, sign_in("example.com", allowed)).unwrap();
        assert_eq!(field(get(&answer, 1).unwrap(), "id").unwrap().as_bytes().unwrap(), &id);
        assert_eq!(get(&answer, 6).is_some(), allowed.is_empty());
        let data = get(&answer, 2).unwrap().as_bytes().unwrap();
        assert_eq!(data[32], USER_PRESENT | USER_VERIFIED);
        let digest = Sha256::new().chain_update(data).chain_update([2; 32]).finalize();
        let signature = Signature::from_der(get(&answer, 3).unwrap().as_bytes().unwrap()).unwrap();
        public.verify_prehash(&digest, &signature).unwrap();
    }
    let refused =
        [("example.org", &[&id[..]][..]), ("example.org", &[]), ("example.com", &[&[9; 32]])];
    for (site, allowed) in refused {
        assert_eq!(send(&key, GET_ASSERTION, sign_in(site, allowed)), Err(NO_CREDENTIALS));
    }
}

#[test]
fn accounts_are_offered_latest_first_and_the_chosen_one_is_used() {
    let mut key = authenticator("accounts");
    create(&key, "example.com", "ada");
    let (id, _) = create(&key, "example.com", "bob");
    create(&key, "example.com", "eve");
    // The same account again replaces the old passkey.
    create(&key, "example.com", "ada");
    key.ask.account = 2;
    let answer = send(&key, GET_ASSERTION, sign_in("example.com", &[])).unwrap();
    let seen = key.ask.seen.lock().unwrap();
    let names: Vec<_> = seen.last().unwrap().accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["ada", "eve", "bob"]);
    assert_eq!(field(get(&answer, 1).unwrap(), "id").unwrap().as_bytes().unwrap(), &id);
    assert_eq!(field(get(&answer, 4).unwrap(), "name").unwrap().as_text(), Some("bob"));
}

#[test]
fn a_new_ssh_key_leaves_the_others_alone() {
    let key = authenticator("ssh");
    // `ssh-keygen` names the same account every time.
    let (first, _) = create(&key, "ssh:", "openssh");
    let (second, _) = create(&key, "ssh:", "openssh");
    for id in [&first, &second] {
        let answer = send(&key, GET_ASSERTION, sign_in("ssh:", &[id])).unwrap();
        assert_eq!(field(get(&answer, 1).unwrap(), "id").unwrap().as_bytes().unwrap(), id);
    }
    assert_eq!(send(&key, GET_ASSERTION, sign_in("ssh:work", &[&first])), Err(NO_CREDENTIALS));
}

#[test]
fn an_older_passkey_goes_only_when_it_may() {
    let key = authenticator("older");
    let (old, _) = create(&key, "example.com", "ada");
    let works = |id: &[u8]| send(&key, GET_ASSERTION, sign_in("example.com", &[id])).is_ok();
    // One for a second factor, next to the first.
    let mut second = creation("example.com", "ada");
    second.pop();
    send(&key, MAKE_CREDENTIAL, second).unwrap();
    assert!(works(&old));
    // The browser gave up while the TPM was busy.
    let mut message = vec![MAKE_CREDENTIAL];
    ciborium::into_writer(&Value::Map(creation("example.com", "ada")), &mut message).unwrap();
    assert_ne!(key.answer(&message, &AtomicBool::new(true))[0], 0);
    assert!(works(&old));
    create(&key, "example.com", "ada");
    assert!(!works(&old));
}

#[test]
fn nothing_happens_without_the_right_pin() {
    let mut key = authenticator("pin");
    key.ask.pins = &["111222"];
    let request = creation("example.com", "bob");
    assert_eq!(send(&key, MAKE_CREDENTIAL, request), Err(OPERATION_DENIED));
    assert!(key.store.load().unwrap().is_empty());
    key.ask.pins = &["493817"];
    create(&key, "example.com", "ada");
    key.ask.pins = &["111222"];
    let request = sign_in("example.com", &[]);
    assert_eq!(send(&key, GET_ASSERTION, request.clone()), Err(OPERATION_DENIED));
    // Firefox asks the same again at once. That must not open another window,
    // but the same a little later must: someone clicked on "Try again".
    let asked = key.ask.seen.lock().unwrap().len();
    assert_eq!(send(&key, GET_ASSERTION, request.clone()), Err(KEEPALIVE_CANCEL));
    assert_eq!(key.ask.seen.lock().unwrap().len(), asked);
    assert_eq!(send(&key, GET_ASSERTION, request.clone()), Err(OPERATION_DENIED));
    std::thread::sleep(AT_ONCE);
    assert_eq!(send(&key, GET_ASSERTION, request.clone()), Err(OPERATION_DENIED));
    assert_eq!(key.ask.seen.lock().unwrap().len(), asked + 2);
    // The silent question whether there is a passkey gets nothing of value.
    let asked = key.ask.seen.lock().unwrap().len();
    let mut silent = request;
    silent.push(entry(5, map(&[("up", false.into())])));
    let answer = send(&key, GET_ASSERTION, silent).unwrap();
    assert_eq!(get(&answer, 2).unwrap().as_bytes().unwrap()[32], 0);
    assert_eq!(get(&answer, 3).unwrap().as_bytes().unwrap(), &der(&[1; 64]));
    assert_eq!(get(&answer, 4), None);
    assert_eq!(key.ask.seen.lock().unwrap().len(), asked);
}

#[test]
fn an_excluded_passkey_and_odd_requests_are_refused() {
    let mut key = authenticator("odd");
    let (id, _) = create(&key, "example.com", "ada");
    let mut request = creation("example.com", "ada");
    request.push(entry(5, Value::Array(vec![credential(&id)])));
    assert_eq!(send(&key, MAKE_CREDENTIAL, request.clone()), Err(CREDENTIAL_EXCLUDED));
    // Nobody is there to see it, so the website learns nothing.
    let pins = std::mem::take(&mut key.ask.pins);
    assert_eq!(send(&key, MAKE_CREDENTIAL, request.clone()), Err(USER_ACTION_TIMEOUT));
    key.ask.pins = pins;
    // Only this website's passkeys count.
    request[1] = entry(2, map(&[("id", "example.org".into())]));
    send(&key, MAKE_CREDENTIAL, request).unwrap();

    let mut other = creation("example.com", "ada");
    other[3] = entry(4, Value::Array(vec![]));
    assert_eq!(send(&key, MAKE_CREDENTIAL, other), Err(UNSUPPORTED_ALGORITHM));
    for site in [
        "",
        "ssh:a b",
        "ssh:ssh:",
        "https://example.com",
        "example.com\nbank.com",
        "Example.com",
        "ex\u{202e}ample.com",
    ] {
        assert_eq!(send(&key, MAKE_CREDENTIAL, creation(site, "ada")), Err(INVALID_PARAMETER));
    }
    let name = creation("example.com", "ada\u{202e}\n\u{200b}x");
    send(&key, MAKE_CREDENTIAL, name).unwrap();
    assert_eq!(key.ask.seen.lock().unwrap().last().unwrap().accounts[0].name, "adax");
}

#[test]
fn damaged_messages_never_panic() {
    let key = authenticator("damaged");
    create(&key, "example.com", "ada");
    let mut good = vec![GET_ASSERTION];
    ciborium::into_writer(&Value::Map(sign_in("example.com", &[&[9; 32]])), &mut good).unwrap();
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    for _ in 0..50_000 {
        let mut message = good.clone();
        for _ in 0..=random() % 3 {
            let at = random() % message.len();
            message[at] = random() as u8;
        }
        message.truncate(1 + random() % (2 * message.len()));
        assert!(!key.answer(&message, &AtomicBool::new(false)).is_empty());
    }
    let nested = [&[GET_ASSERTION][..], &[0x81; 5000]].concat();
    assert_eq!(key.answer(&nested, &AtomicBool::new(false)), [INVALID_CBOR]);
}

#[test]
fn signatures_are_encoded_like_everyone_elses() {
    for n in 1..200_u8 {
        let mut signature = [n; 64];
        signature[..usize::from(n % 40)].fill(0);
        if let Ok(expected) = Signature::from_slice(&signature) {
            assert_eq!(der(&signature), expected.to_der().as_bytes());
        }
    }
}
