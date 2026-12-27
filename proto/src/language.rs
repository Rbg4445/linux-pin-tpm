use std::{env, fs};

/// Whether to speak Turkish: the language of the session, or else of the system.
/// Whoever starts a program chooses its environment, so this may only pick words.
pub fn turkish() -> bool {
    let session = ["LC_ALL", "LC_MESSAGES", "LANG"].map(|name| env::var(name).unwrap_or_default());
    choose(session, || {
        // Arch and Fedora, Debian and Ubuntu. Services and polkit have no session.
        ["/etc/locale.conf", "/etc/default/locale"]
            .iter()
            .find_map(|file| system_language(&fs::read_to_string(file).ok()?))
    })
}

fn choose(session: [String; 3], system: impl FnOnce() -> Option<String>) -> bool {
    let language = session.into_iter().find(|v| !v.is_empty()).or_else(system).unwrap_or_default();
    language.split(['_', '.']).next() == Some("tr")
}

fn system_language(file: &str) -> Option<String> {
    let value = file.lines().find_map(|line| line.strip_prefix("LANG="))?;
    Some(value.trim_matches('"').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_comes_before_the_system() {
        let turkish = |all: &str, messages: &str, lang: &str, system: &str| {
            choose([all, messages, lang].map(String::from), || system_language(system))
        };
        assert!(turkish("", "", "tr_TR.UTF-8", ""));
        assert!(turkish("", "", "", "# x\nLC_TIME=en_US.UTF-8\nLANG=\"tr_TR.UTF-8\"\n"));
        assert!(turkish("tr", "", "en_US.UTF-8", ""));
        assert!(!turkish("C.UTF-8", "", "tr_TR.UTF-8", ""));
        assert!(!turkish("", "en_US.UTF-8", "tr_TR.UTF-8", ""));
        assert!(!turkish("", "", "de_DE.UTF-8", "LANG=tr_TR.UTF-8\n"));
        assert!(!turkish("", "", "trv_TW.UTF-8", ""));
        assert!(!turkish("", "", "", "LC_TIME=tr_TR.UTF-8\n"));
    }
}
