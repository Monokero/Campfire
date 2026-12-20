//! Workbench controls. An empty marker is the opt-out flag; only the panel
//! thread writes position/fold preferences, and neither file is a player save.
use super::Mode;
use campfire_protocol::{Action, OverlayInfo};
use std::{
    env, fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{
        EVENT_MODIFY_STATE, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject,
    },
};

pub struct Controls {
    disabled: PathBuf,
    enabled: bool,
    save_error: bool,
    demo: Demo,
}

impl Controls {
    pub fn new(dir: &Path, mode: Mode) -> Self {
        let disabled = dir.join("checklist-off");
        Self {
            enabled: !disabled.exists(),
            disabled,
            save_error: false,
            demo: Demo::new(mode),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Handle UI actions as state reads from the engine's perspective. Opening
    /// a preview should not interrupt a reply or affect the current character.
    pub fn handle(&mut self, action: &mut Action) {
        match *action {
            Action::Overlay(enabled) => {
                self.enabled = enabled;
                let result = if enabled {
                    fs::remove_file(&self.disabled).or_else(|e| {
                        if e.kind() == io::ErrorKind::NotFound {
                            Ok(())
                        } else {
                            Err(e)
                        }
                    })
                } else {
                    fs::File::options()
                        .write(true)
                        .create(true)
                        .truncate(false)
                        .open(&self.disabled)
                        .map(drop)
                };
                self.save_error = result.is_err();
            }
            Action::OverlayDemo(show) => self.demo.set(show),
            _ => return,
        }
        *action = Action::State;
    }

    pub fn describe(&mut self, (reason, pending): (&str, usize), available: bool) -> OverlayInfo {
        OverlayInfo {
            enabled: self.enabled,
            reason: if !self.enabled {
                "off"
            } else if !available {
                "unavailable"
            } else {
                reason
            }
            .into(),
            pending,
            demo: self.demo.status().into(),
            save_error: self.save_error,
        }
    }
}

/// The standalone launcher owns its private log, profile and process. Named
/// events let the workbench observe manual starts/exits as well as its own.
/// Hidden QA never queries or signals the normal user's demo events.
struct Demo {
    exe: Option<PathBuf>,
    hidden: bool,
    stop: Vec<u16>,
    ready: Vec<u16>,
    child: Option<Child>,
    failed: bool,
}

impl Demo {
    fn new(mode: Mode) -> Self {
        let hidden = mode == Mode::Hidden;
        let suffix = if hidden {
            format!(".hidden.{}", std::process::id())
        } else {
            String::new()
        };
        let name = format!(
            r"Local\Campfire.KethDemo.{}{suffix}",
            env!("CARGO_PKG_VERSION")
        );
        Self {
            exe: env::current_exe()
                .ok()
                .filter(|_| mode != Mode::Preview && env::var_os("CAMPFIRE_DEMO_CHILD").is_none())
                .map(|path| path.with_file_name("克斯清单演示.exe")),
            hidden,
            stop: format!("{name}\0").encode_utf16().collect(),
            ready: format!("{name}.ready\0").encode_utf16().collect(),
            child: None,
            failed: false,
        }
    }

    fn status(&mut self) -> &'static str {
        let Some(exe) = &self.exe else {
            return "missing";
        };
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(None) => {}
                result => {
                    self.failed = !matches!(result, Ok(Some(code)) if code.success());
                    self.child = None;
                }
            }
        }
        if let Some(stopped) = event(&self.stop, false) {
            self.failed = false;
            if stopped {
                "stopping"
            } else if event(&self.ready, false) == Some(true) {
                "on"
            } else {
                "starting"
            }
        } else if self.child.is_some() {
            "starting"
        } else if !exe.is_file() {
            "missing"
        } else if self.failed {
            "failed"
        } else {
            "off"
        }
    }

    fn set(&mut self, show: bool) {
        let state = self.status();
        if !show {
            if matches!(state, "on" | "starting") {
                event(&self.stop, true);
            }
            return;
        }
        if !matches!(state, "off" | "failed") {
            return;
        }
        let Some(exe) = &self.exe else { return };
        // Fixed sibling, fixed switch, no shell or arguments supplied by the UI.
        self.child = Command::new(exe)
            .arg(if self.hidden {
                "--start-hidden"
            } else {
                "--start"
            })
            .env("CAMPFIRE_DEMO_PARENT", std::process::id().to_string())
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        self.failed = self.child.is_none();
    }
}

fn event(name: &[u16], signal: bool) -> Option<bool> {
    let access = if signal {
        EVENT_MODIFY_STATE
    } else {
        SYNCHRONIZATION_SYNCHRONIZE
    };
    // SAFETY: the event names are NUL-terminated UTF-16 above, handles are
    // only used here. This never blocks the timer or watcher.
    unsafe {
        let handle = OpenEventW(access, 0, name.as_ptr());
        if handle.is_null() {
            return None;
        }
        let result = if signal {
            SetEvent(handle) != 0
        } else {
            WaitForSingleObject(handle, 0) == WAIT_OBJECT_0
        };
        CloseHandle(handle);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opt_out_survives_reopen_and_does_not_reset_position() {
        let path = env::temp_dir().join(format!("campfire-access-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let layout = path.join(super::super::SETTINGS);
        fs::write(&layout, "unchanged").unwrap();
        let mut controls = Controls::new(&path, Mode::Preview);
        assert!(controls.enabled());
        let mut action = Action::Overlay(false);
        controls.handle(&mut action);
        assert!(matches!(action, Action::State));
        let hidden = controls.describe(("ready", 2), true);
        assert!(!hidden.enabled && !hidden.save_error && hidden.reason == "off");
        let mut other = Controls::new(&path, Mode::Preview);
        assert!(!other.enabled());
        other.handle(&mut Action::Overlay(true));
        assert!(Controls::new(&path, Mode::Preview).enabled());
        assert_eq!(other.describe(("ready", 2), false).reason, "unavailable");
        assert_eq!(fs::read_to_string(&layout).unwrap(), "unchanged");
        fs::remove_file(layout).unwrap();
        fs::remove_dir(&path).unwrap();
        let mut volatile = Controls::new(&path, Mode::Preview);
        volatile.handle(&mut Action::Overlay(false));
        let result = volatile.describe(("waiting", 0), true);
        assert!(result.save_error && !result.enabled);
    }
}
