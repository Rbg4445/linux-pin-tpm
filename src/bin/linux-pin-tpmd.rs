use linux_pin_tpm::{Engine, Service, TpmSource, client::DEFAULT_SOCKET, daemon, pinkdf::Params};
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use std::{process::ExitCode, time::Duration};

const USAGE: &str = "\
usage: linux-pin-tpmd [--socket PATH] [--state DIR] [--device PATH] [--stuck-after SECONDS]
                      [--insecure-swtpm PORT]
       linux-pin-tpmd --show-tpm

--show-tpm        print the TPM's maker and firmware, and stop
--device          the TPM, /dev/tpmrm0 by default
--insecure-swtpm  use a simulated TPM on localhost. For tests only: any program
                  on this machine can then find out the PIN";

fn main() -> ExitCode {
    let mut socket = DEFAULT_SOCKET.to_string();
    let mut state = "/var/lib/linux-pin-tpm".to_string();
    let mut tpm = TpmSource::Device("/dev/tpmrm0".into());
    let mut stuck_after = daemon::STUCK_AFTER;
    if std::env::args().skip(1).eq(["--show-tpm"]) {
        return show_tpm(&tpm);
    }
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let ok = match (arg.as_str(), args.next()) {
            ("--socket", Some(v)) => {
                socket = v;
                true
            }
            ("--state", Some(v)) => {
                state = v;
                true
            }
            ("--device", Some(v)) => {
                tpm = TpmSource::Device(v);
                true
            }
            ("--insecure-swtpm", Some(v)) => {
                v.parse().map(|p| tpm = TpmSource::InsecureSwtpm(p)).is_ok()
            }
            ("--stuck-after", Some(v)) => {
                v.parse().map(|s| stuck_after = Duration::from_secs(s)).is_ok()
            }
            _ => false,
        };
        if !ok {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    if let TpmSource::InsecureSwtpm(_) = tpm {
        eprintln!("warning: using a simulated TPM, which protects nothing");
    }
    // Neither a core file nor a process of the same user may show a PIN.
    if let Err(e) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("error: cannot protect the memory: {e}");
        return ExitCode::FAILURE;
    }
    let result = Service::new(state.into(), tpm, Params::DEFAULT)
        .map_err(|e| e.to_string())
        .and_then(|s| daemon::serve(s, socket.as_ref(), stuck_after).map_err(|e| e.to_string()));
    if let Err(e) = result {
        eprintln!("error: {e}");
    }
    ExitCode::FAILURE
}

/// Stops there: it touches neither the PINs nor the TPM's counter.
fn show_tpm(tpm: &TpmSource) -> ExitCode {
    let shown = Engine::connect(tpm, Params::DEFAULT).and_then(|mut engine| {
        let tries = engine.lockout_status()?;
        println!("{}", engine.chip()?);
        println!(
            "wrong attempts: {} of {}, one forgotten every {} s",
            tries.failed_attempts, tries.max_attempts, tries.recovery_seconds
        );
        Ok(())
    });
    match shown {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
