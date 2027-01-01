//! Runs in the user's session and answers what browsers ask the security key.

use linux_pin_tpm_passkey::{
    DEVICE_SOCKET,
    ctap::Authenticator,
    dialog::Window,
    hid::{self, Event, Hid, Report},
    keys::{Daemon, Keys},
    store::{Hex, Store},
};
use linux_pin_tpm_proto::client;
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::Duration,
};

const USAGE: &str = "\
usage: linux-pin-tpm-passkey [--socket PATH] [--device-socket PATH] [--data DIR] [--dialog PROGRAM]
       linux-pin-tpm-passkey [--data DIR] --list yes | --delete ID

Shows browsers a security key whose passkeys need this computer's PIN.
--list    print which passkeys there are, as JSON, without their keys
--delete  forget one for good";

enum Input {
    Report(Report),
    Answer(u64, Vec<u8>),
    Gone,
}

struct Active {
    channel: u32,
    number: u64,
    cancel: Arc<AtomicBool>,
}

fn main() -> ExitCode {
    let mut socket = PathBuf::from(client::DEFAULT_SOCKET);
    let mut device = PathBuf::from(DEVICE_SOCKET);
    let mut program = PathBuf::from("/usr/local/bin/linux-pin-tpm-dialog");
    let mut data =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/linux-pin-tpm"));
    let (mut list, mut delete) = (false, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next().map(PathBuf::from);
        match (arg.to_str(), value) {
            (Some("--socket"), Some(v)) => socket = v,
            (Some("--device-socket"), Some(v)) => device = v,
            (Some("--dialog"), Some(v)) => program = v,
            (Some("--data"), Some(v)) => data = Some(v),
            (Some("--list"), Some(v)) if v.as_os_str() == "yes" => list = true,
            (Some("--delete"), Some(v)) => delete = Some(v),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(data) = data else {
        eprintln!("error: no home directory");
        return ExitCode::FAILURE;
    };
    if list || delete.is_some() {
        return match look_after(&Store::new(data), delete) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    // Neither a core file nor another program of the user may show a PIN.
    if let Err(e) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("error: cannot protect the memory: {e}");
        return ExitCode::FAILURE;
    }
    let keys = Daemon { socket };
    // Without a PIN, a security key would only be in the way of real ones.
    while !keys.has_pin() {
        thread::sleep(Duration::from_secs(30));
    }
    let authenticator = Authenticator::new(keys, Window { program }, Store::new(data));
    if let Err(e) = UnixStream::connect(&device).and_then(|d| serve(d, Arc::new(authenticator))) {
        eprintln!("error: {}: {e}", device.display());
    }
    ExitCode::FAILURE
}

/// Deletes a passkey, or lists them: on one line, for the settings window.
fn look_after(store: &Store, delete: Option<PathBuf>) -> io::Result<()> {
    if let Some(id) = delete {
        let id = id.to_str().and_then(|id| Hex::try_from(id.to_owned()).ok());
        return match id {
            Some(id) if store.delete(&id)? => Ok(()),
            _ => Err(io::Error::other("there is no such passkey")),
        };
    }
    let all: Vec<_> = store
        .load()?
        .into_iter()
        .map(|p| {
            let name = if p.user_name.is_empty() { p.display_name } else { p.user_name };
            serde_json::json!({ "id": String::from(p.id), "site": p.site, "name": name })
        })
        .collect();
    println!("{}", serde_json::Value::from(all));
    Ok(())
}

fn serve(
    mut device: UnixStream,
    authenticator: Arc<Authenticator<Daemon, Window>>,
) -> io::Result<()> {
    let (sender, inputs) = channel();
    let (mut reader, reports) = (device.try_clone()?, sender.clone());
    thread::spawn(move || {
        let mut report = [0; hid::REPORT_LEN];
        while reader.read_exact(&mut report).is_ok() && reports.send(Input::Report(report)).is_ok()
        {
        }
        let _ = reports.send(Input::Gone);
    });

    let mut hid = Hid::default();
    let mut active: Option<Active> = None;
    let mut number = 0;
    let give_up = |active: &mut Option<Active>| {
        if let Some(active) = active.take() {
            active.cancel.store(true, Ordering::Relaxed);
        }
    };
    loop {
        let answer = match inputs.recv_timeout(Duration::from_millis(100)) {
            Ok(Input::Report(report)) => match hid.receive(&report) {
                Event::None => Vec::new(),
                Event::Send(reports) => reports,
                Event::Request { channel, .. } if active.is_some() => hid::busy(channel),
                Event::Request { channel, data } => {
                    number += 1;
                    let cancel = Arc::new(AtomicBool::new(false));
                    active = Some(Active { channel, number, cancel: cancel.clone() });
                    let (authenticator, sender) = (authenticator.clone(), sender.clone());
                    thread::spawn(move || {
                        let answer = authenticator.answer(&data, &cancel);
                        let _ = sender.send(Input::Answer(number, answer));
                    });
                    Vec::new()
                }
                // The request ends with an answer that says so.
                Event::Cancel(channel) => {
                    if let Some(active) = active.as_ref().filter(|a| a.channel == channel) {
                        active.cancel.store(true, Ordering::Relaxed);
                    }
                    Vec::new()
                }
                Event::AllGone => {
                    give_up(&mut active);
                    Vec::new()
                }
                Event::Restart(channel, reports) => {
                    if active.as_ref().is_some_and(|a| a.channel == channel) {
                        give_up(&mut active);
                    }
                    reports
                }
            },
            Ok(Input::Answer(number, data)) => match active.take_if(|a| a.number == number) {
                Some(active) => hid::answer(active.channel, &data),
                None => Vec::new(),
            },
            Ok(Input::Gone) | Err(RecvTimeoutError::Disconnected) => {
                give_up(&mut active);
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Err(RecvTimeoutError::Timeout) => {
                let mut reports = hid.tick().unwrap_or_default();
                if let Some(active) = &active {
                    reports.extend(hid::keepalive(active.channel));
                }
                reports
            }
        };
        for report in answer {
            device.write_all(&report)?;
        }
    }
}
