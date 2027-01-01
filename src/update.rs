//! Whether there is a newer release. Only looks: nothing is downloaded or installed,
//! since what checks logins should only change when its owner wants it to.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LATEST: &str = "https://github.com/Rbg4445/linux-pin-tpm/releases/latest";

type Version = [u32; 3];

/// The newest release if it is newer than this program, `Ok(None)` if not. Asks GitHub,
/// which learns the address of this computer like from any visitor, and nothing else.
pub fn newer() -> io::Result<Option<String>> {
    // That page forwards to the one of the release, whose address ends in its tag.
    let output = Command::new("curl")
        // Without the user's own settings for curl, which could do anything.
        .args(["--disable", "--silent", "--max-time", "15", "--proto", "=https"])
        .args(["--output", "/dev/null", "--write-out", "%{redirect_url}", LATEST])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    let latest =
        release(&String::from_utf8_lossy(&output.stdout)).ok_or(io::ErrorKind::InvalidData)?;
    let own = version(env!("CARGO_PKG_VERSION")).ok_or(io::ErrorKind::InvalidData)?;
    Ok((latest > own).then(|| latest.map(|n| n.to_string()).join(".")))
}

/// Only numbers get through, whatever the answer was.
fn release(address: &str) -> Option<Version> {
    let pages = LATEST.strip_suffix("latest")?;
    version(address.strip_prefix(pages)?.strip_prefix("tag/v")?)
}

fn version(text: &str) -> Option<Version> {
    let mut parts = text.split('.');
    let mut number = || {
        let part = parts.next()?;
        part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())?
    };
    let version = [number()?, number()?, number()?];
    parts.next().is_none().then_some(version)
}

fn note() -> Option<PathBuf> {
    let cache = env::var_os("XDG_CACHE_HOME").filter(|dir| !dir.is_empty());
    let cache = cache
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".cache")))?;
    Some(cache.join("linux-pin-tpm.told"))
}

/// Whether the user has already been told about this release.
pub fn told(release: &str) -> bool {
    note().and_then(|file| fs::read_to_string(file).ok()).is_some_and(|text| text == release)
}

pub fn remember(release: &str) {
    if let Some(file) = note() {
        if let Some(folder) = file.parent() {
            let _ = fs::create_dir_all(folder);
        }
        // At worst the message comes once more after the next login.
        let _ = fs::write(file, release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_release_of_ours_counts() {
        let ours = "https://github.com/Rbg4445/linux-pin-tpm/releases/";
        assert_eq!(release(&format!("{ours}tag/v0.10.2")), Some([0, 10, 2]));
        for other in ["", "tag/v1.2", "tag/v1.2.3.4", "tag/v1.2.x", "tag/v1..3", "tag/v+1.2.3"] {
            assert_eq!(release(&format!("{ours}{other}")), None, "{other}");
        }
        assert_eq!(release("https://example.org/releases/tag/v9.9.9"), None);
        assert_eq!(release("tag/v9.9.9"), None);
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("0.10.0") > version("0.9.1"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert!(version(env!("CARGO_PKG_VERSION")).is_some());
    }
}
