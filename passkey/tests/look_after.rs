//! The settings window lists and deletes passkeys with the real program.

use std::{env, fs, process::Command};

#[test]
fn lists_and_deletes() {
    let dir = env::temp_dir().join(format!("lpt-look-after-{}", std::process::id()));
    let run = |args: [&str; 2]| {
        let output = Command::new(env!("CARGO_BIN_EXE_linux-pin-tpm-passkey"))
            .args(["--data".as_ref(), dir.as_os_str()])
            .args(args)
            .output()
            .unwrap();
        (output.status.success(), String::from_utf8(output.stdout).unwrap())
    };
    assert_eq!(run(["--list", "yes"]), (true, "[]\n".into()));
    assert!(!run(["--delete", "0a"]).0);

    fs::create_dir_all(&dir).unwrap();
    // A website chose these words; they must stay on one line.
    let file = r#"[{"id":"0a","site":"a.example","user_id":"01","user_name":"x\"\ny","display_name":"X","key":"5ec3e7"},
                   {"id":"0b","site":"b.example","user_id":"02","user_name":"","display_name":"Y","key":"5ec3e7"}]"#;
    fs::write(dir.join("passkeys.json"), file).unwrap();
    let (ok, list) = run(["--list", "yes"]);
    assert!(ok && list.lines().count() == 1, "{list}");
    assert!(!list.contains("5ec3e7"), "the key is nobody's business: {list}");
    let list: serde_json::Value = serde_json::from_str(&list).unwrap();
    assert_eq!(list[0]["name"], "x\"\ny");
    assert_eq!(list[1]["name"], "Y");

    assert!(!run(["--delete", "0A0"]).0);
    assert!(run(["--delete", "0a"]).0);
    let left = fs::read_to_string(dir.join("passkeys.json")).unwrap();
    assert!(!left.contains("a.example") && left.contains("b.example"));

    fs::write(dir.join("passkeys.json"), "damaged").unwrap();
    assert!(!run(["--list", "yes"]).0);
    fs::remove_dir_all(dir).unwrap();
}
