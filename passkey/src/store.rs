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
        // Two at once would write over each other.
        let _one = self.writing.lock().unwrap();
        let mut all = self.load()?;
        if replace {
            all.retain(|p| p.site != passkey.site || p.user_id != passkey.user_id);
        }
        all.push(passkey);
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let tmp = self.dir.join("passkeys.json.tmp");
        let mut file =
            OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(&all)?)?;
        file.sync_all()?;
        fs::rename(&tmp, self.dir.join("passkeys.json"))?;
        File::open(&self.dir)?.sync_all()
    }
}
