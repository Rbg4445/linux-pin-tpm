use linux_pin_tpm::{Engine, Error, KeyBlob, Pin, Result};
use std::{io, path::Path, process::ExitCode};

const USAGE: &str = "\
usage: linux-pin-tpm <enroll|verify> <key-file> [--stdin]
       linux-pin-tpm status

Talks to swtpm on 127.0.0.1, port $SWTPM_PORT (default 2321).
--stdin reads the PIN from standard input instead of prompting.
exit codes: 0 ok, 1 wrong PIN, 2 TPM lockout, 3 other error";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["enroll", path] => enroll(path.as_ref(), false),
        ["enroll", path, "--stdin"] => enroll(path.as_ref(), true),
        ["verify", path] => verify(path.as_ref(), false),
        ["verify", path, "--stdin"] => verify(path.as_ref(), true),
        ["status"] => status(),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(3);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(match e {
                Error::WrongPin => 1,
                Error::LockedOut => 2,
                _ => 3,
            })
        }
    }
}

fn connect() -> Result<Engine> {
    let port = match std::env::var("SWTPM_PORT") {
        Ok(p) => p
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "SWTPM_PORT is not a port"))?,
        Err(_) => 2321,
    };
    Engine::connect_swtpm(port)
}

fn read_pin(prompt: &str, stdin: bool) -> Result<Pin> {
    if stdin {
        let mut line = String::with_capacity(64);
        io::stdin().read_line(&mut line)?;
        while line.ends_with(['\n', '\r']) {
            line.pop();
        }
        Pin::new(line)
    } else {
        Pin::new(rpassword::prompt_password(prompt)?)
    }
}

fn enroll(path: &Path, stdin: bool) -> Result<()> {
    if path.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "key file already exists").into());
    }
    let pin = read_pin("New PIN: ", stdin)?;
    let mut engine = connect()?;
    let blob = engine.enroll(&pin)?;
    if !stdin {
        // Checked by the TPM, so a typo is caught before the key is saved.
        engine.verify(&blob, &read_pin("Repeat PIN: ", false)?)?;
    }
    blob.save_new(path)?;
    println!("PIN enrolled");
    Ok(())
}

fn verify(path: &Path, stdin: bool) -> Result<()> {
    let blob = KeyBlob::load(path)?;
    let pin = read_pin("PIN: ", stdin)?;
    connect()?.verify(&blob, &pin)?;
    println!("PIN accepted");
    Ok(())
}

fn status() -> Result<()> {
    let s = connect()?.lockout_status()?;
    println!(
        "failed attempts: {}/{} (one forgotten every {} s)",
        s.failed_attempts, s.max_attempts, s.recovery_seconds
    );
    Ok(())
}
