//! Which passkeys there are. No secrets: the TPM encrypted the keys. The list
//! of websites and accounts is private, though, hence the file mode.

use serde::{Deserialize, Serialize};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
    sync::Mutex,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passkey {
    pub id: Hex,
    /// The website, such as `github.com`.
    pub site: String,
    pub user_id: Hex,
    pub user_name: String,
    pub display_name: String,
    pub key: Hex,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hex(pub Vec<u8>);

impl From<Hex> for String {
    fn from(hex: Hex) -> String {
        hex.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl TryFrom<String> for Hex {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let digits: Option<Vec<u8>> =
            text.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
        match digits {
            Some(digits) if digits.len() % 2 == 0 => {
                Ok(Hex(digits.chunks(2).map(|d| d[0] << 4 | d[1]).collect()))
            }
            _ => Err("not hexadecimal"),
        }
    }
}

pub struct Store {
    dir: PathBuf,
    writing: Mutex<()>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Store { dir, writing: Mutex::default() }
    }

    pub fn load(&self) -> io::Result<Vec<Passkey>> {
        match fs::read(self.dir.join("passkeys.json")) {
            // A damaged file is an error, or the next change would erase it.
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// With `replace`, an older passkey for the same account goes.
    pub fn add(&self, passkey: Passkey, replace: bool) -> io::Result<()> {
        self.change(|all| {
            if replace {
                all.retain(|p| p.site != passkey.site || p.user_id != passkey.user_id);
            }
            all.push(passkey);
        })
    }

    /// Forgets a passkey for good. False if there is none with this ID.
    pub fn delete(&self, id: &Hex) -> io::Result<bool> {
        let mut found = false;
        self.change(|all| {
            let before = all.len();
            all.retain(|p| p.id != *id);
            found = all.len() < before;
        })?;
        Ok(found)
    }

    fn change(&self, edit: impl FnOnce(&mut Vec<Passkey>)) -> io::Result<()> {
        // Two at once would write over each other: threads here, and the settings
        // window, which is another program.
        let _one = self.writing.lock().unwrap();
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let dir = File::open(&self.dir)?;
        rustix::fs::flock(&dir, rustix::fs::FlockOperation::LockExclusive)?;
        let mut all = self.load()?;
        let before = all.clone();
        edit(&mut all);
        if all == before {
            return Ok(());
        }
        let tmp = self.dir.join("passkeys.json.tmp");
        let mut file =
            OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(&all)?)?;
        file.sync_all()?;
        fs::rename(&tmp, self.dir.join("passkeys.json"))?;
        dir.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passkey(id: u8, site: &str) -> Passkey {
        Passkey {
            id: Hex(vec![id; 4]),
            site: site.into(),
            user_id: Hex(vec![id]),
            user_name: String::new(),
            display_name: String::new(),
            key: Hex(vec![9]),
        }
    }

    #[test]
    fn deletes_only_the_one_that_is_named() {
        let dir = std::env::temp_dir().join(format!("lpt-store-{}", std::process::id()));
        let store = Store::new(dir.clone());
        assert!(!store.delete(&Hex(vec![1; 4])).unwrap());
        store.add(passkey(1, "a.example"), true).unwrap();
        store.add(passkey(2, "a.example"), true).unwrap();
        // Another program, with the same file.
        assert!(Store::new(dir.clone()).delete(&Hex(vec![1; 4])).unwrap());
        assert!(!store.delete(&Hex(vec![1; 4])).unwrap());
        assert_eq!(store.load().unwrap(), [passkey(2, "a.example")]);
        fs::write(dir.join("passkeys.json"), "damaged").unwrap();
        assert!(store.delete(&Hex(vec![2; 4])).is_err());
        assert_eq!(fs::read(dir.join("passkeys.json")).unwrap(), b"damaged");
        fs::remove_dir_all(dir).unwrap();
    }
}
