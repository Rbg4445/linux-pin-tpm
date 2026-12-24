use linux_pin_tpm::{Service, client::DEFAULT_SOCKET, daemon};
use std::{process::ExitCode, time::Duration};

const USAGE: &str = "\
usage: linux-pin-tpmd [--socket PATH] [--state DIR] [--swtpm-port PORT] [--stuck-after SECONDS]";

fn main() -> ExitCode {
    let mut socket = DEFAULT_SOCKET.to_string();
    let mut state = "/var/lib/linux-pin-tpm".to_string();
    let mut port = 2321;
    let mut stuck_after = daemon::STUCK_AFTER;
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
            ("--swtpm-port", Some(v)) => v.parse().map(|p| port = p).is_ok(),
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
    let result = Service::new(state.into(), port)
        .map_err(|e| e.to_string())
        .and_then(|s| daemon::serve(s, socket.as_ref(), stuck_after).map_err(|e| e.to_string()));
    if let Err(e) = result {
        eprintln!("error: {e}");
    }
    ExitCode::FAILURE
}
