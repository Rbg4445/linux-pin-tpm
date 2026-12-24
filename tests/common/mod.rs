//! Starts a private `swtpm` process for each test.
#![allow(dead_code)] // each test binary uses a different part

use linux_pin_tpm::{Engine, Pin, TpmSource, pinkdf::Params};
use std::{
    fs,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU16, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

static NEXT_PORT: AtomicU16 = AtomicU16::new(0);

pub struct Swtpm {
    pub child: Child,
    pub port: u16,
    pub dir: PathBuf,
}

impl Swtpm {
    pub fn start() -> Self {
        let port = loop {
            // Spread by process, so test binaries can run side by side.
            let base = 20000 + (std::process::id() % 300) as u16 * 40;
            let p = base + NEXT_PORT.fetch_add(2, Ordering::Relaxed);
            let free = |p| TcpListener::bind(("127.0.0.1", p)).is_ok();
            if free(p) && free(p + 1) {
                break p;
            }
        };
        let dir = std::env::temp_dir().join(format!("lpt-{}-{port}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let child = Self::spawn(port, &dir);
        Swtpm { child, port, dir }
    }

    fn spawn(port: u16, dir: &std::path::Path) -> Child {
        let child = Command::new("swtpm")
            .args(["socket", "--tpm2", "--flags", "not-need-init,startup-clear"])
            .args(["--tpmstate", &format!("dir={}", dir.display())])
            .args(["--server", &format!("type=tcp,port={port},bindaddr=127.0.0.1")])
            .args(["--ctrl", &format!("type=tcp,port={},bindaddr=127.0.0.1", port + 1)])
            .stdout(Stdio::null())
            .spawn()
            .expect("swtpm is installed");
        // A bind fails once swtpm listens; connecting would use up its client slot.
        let deadline = Instant::now() + Duration::from_secs(10);
        while TcpListener::bind(("127.0.0.1", port + 1)).is_ok()
            || TcpListener::bind(("127.0.0.1", port)).is_ok()
        {
            assert!(Instant::now() < deadline, "swtpm did not start");
            sleep(Duration::from_millis(20));
        }
        child
    }

    /// Power cut: no orderly TPM shutdown, same persistent state.
    pub fn power_cycle(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        self.child = Self::spawn(self.port, &self.dir);
    }

    pub fn engine(&self) -> Engine {
        Engine::connect(&self.source(), Params::MINIMUM).unwrap()
    }

    pub fn source(&self) -> TpmSource {
        TpmSource::InsecureSwtpm(self.port)
    }

    pub fn dictionary_lockout(&self, args: &[&str]) {
        let status = Command::new("tpm2_dictionarylockout")
            .args(["-T", &format!("swtpm:host=127.0.0.1,port={}", self.port)])
            .args(args)
            .status()
            .expect("tpm2-tools is installed");
        assert!(status.success());
    }
}

impl Drop for Swtpm {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub fn pin(s: &str) -> Pin {
    Pin::new(s.into()).unwrap()
}
