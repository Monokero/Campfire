//! The daemon owns the timer, including when no workbench is open. Only the
//! explicitly confirmed version may request a restart. No game data goes to GitHub.
use campfire_protocol::{Action, directory};
use std::{
    env, fs,
    io::{self, BufRead, BufReader},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(180);

fn run(install: &str) -> io::Result<String> {
    let exe = env::current_exe()?;
    let system = env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
    let mut child = Command::new(
        std::path::Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    )
    .args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("update.ps1"),
    ])
    .env("CAMPFIRE_BIN", exe.parent().ok_or(io::ErrorKind::NotFound)?)
    .env("CAMPFIRE_CACHE", directory().join("updates"))
    .env(
        "CAMPFIRE_PUBLIC_KEY",
        include_str!("update-public.txt").trim(),
    )
    .env("CAMPFIRE_VERSION", env!("CARGO_PKG_VERSION"))
    .env("CAMPFIRE_INSTALL", install)
    .env("CAMPFIRE_PARENT", std::process::id().to_string())
    .creation_flags(0x08000000) // CREATE_NO_WINDOW
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
    let value = line.trim();
    if !install.is_empty() && value == "prepared" {
        // The helper has reverified and staged the archive. It waits until
        // this process exits before moving any installed file.
        return Ok(value.into());
    }
    if child.wait()?.success() && install.is_empty() && (value == "current" || version(value)) {
        return Ok(value.into());
    }
    Err(io::ErrorKind::InvalidData.into())
}

fn version(text: &str) -> bool {
    text.split('.').count() == 3
        && text
            .split('.')
            .all(|v| v.parse::<u32>().is_ok_and(|part| part.to_string() == v))
}

pub struct Updates {
    pub status: String,
    next: Instant,
    worker: Option<Receiver<String>>,
}
impl Updates {
    pub fn new() -> Self {
        // Public release feed only accepts stable x.y.z versions.
        let enabled = env!("CARGO_PKG_VERSION_PRE").is_empty()
            && match env::var("CAMPFIRE_UPDATES").as_deref() {
                Ok("on") => true,
                Ok("off") => false,
                _ => {
                    !cfg!(debug_assertions)
                        && env::var_os("CAMPFIRE_DATA_DIR").is_none()
                        && env::current_exe()
                            .is_ok_and(|p| p.with_file_name("THIRD-PARTY-NOTICES.txt").is_file())
                }
            };
        let mut status = if enabled { "" } else { "off" };
        let mut next = Instant::now();
        if enabled && fs::remove_file(directory().join("updates/failed")).is_ok() {
            status = "failed";
            next += INTERVAL;
        }
        Self {
            status: status.into(),
            next,
            worker: None,
        }
    }
    fn start(&mut self, install: String) {
        if self.worker.is_some() || self.status == "off" {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let applying = !install.is_empty();
        self.worker = Some(rx);
        self.status = if applying { "installing" } else { "checking" }.into();
        let _ = thread::Builder::new()
            .name("campfire-updates".into())
            .spawn(move || {
                let status = run(&install)
                    .unwrap_or_else(|_| if applying { "failed" } else { "offline" }.into());
                let _ = tx.send(status);
            });
    }
    pub fn handle(&mut self, action: &mut Action) {
        match action {
            Action::CheckUpdate => {
                self.start(String::new());
            }
            Action::InstallUpdate(v) => {
                if version(v) && *v == self.status {
                    self.start(v.clone())
                }
            }
            _ => return,
        }
        *action = Action::State;
    }
    pub fn poll(&mut self) -> bool {
        if let Some(worker) = &self.worker {
            self.status = match worker.try_recv() {
                Ok(s) => s,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => "failed".into(),
            };
            self.worker = None;
            self.next = Instant::now() + INTERVAL;
            return self.status == "prepared";
        }
        if self.status != "off" && Instant::now() >= self.next {
            self.start(String::new());
        }
        false
    }
    pub fn ready(&self) -> bool {
        self.status
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_needs_exact_ready_version() {
        let mut updater = Updates {
            status: "0.5.0".into(),
            next: Instant::now() + INTERVAL,
            worker: None,
        };
        for request in ["0.3.1", "0.5.1", "checking", "", "1.2", "0.5.0/../bin"] {
            let mut action = Action::InstallUpdate(request.into());
            updater.handle(&mut action);
            assert!(matches!(action, Action::State));
            assert!(updater.worker.is_none() && updater.ready());
        }
        assert!(!updater.poll());
    }
}
