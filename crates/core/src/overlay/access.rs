//! Workbench controls. An empty marker is the opt-out flag; only the panel
//! thread writes position/fold preferences, and neither file is a player save.
use super::Mode;
use campfire_protocol::{Action, OverlayInfo, OverlayPriorities};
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
    priority_path: PathBuf,
    priorities: OverlayPriorities,
    priority_error: bool,
    demo: Demo,
}

impl Controls {
    pub fn new(dir: &Path, mode: Mode) -> Self {
        let disabled = dir.join("checklist-off");
        let priority_path = dir.join("checklist-priorities-v1.json");
        let preferences = match fs::read(&priority_path) {
            Ok(bytes) => serde_json::from_slice(&bytes).ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(OverlayPriorities::default()),
            Err(_) => None,
        };
        Self {
            enabled: !disabled.exists(),
            disabled,
            save_error: false,
            priority_path,
            priorities: preferences.unwrap_or_default(),
            priority_error: preferences.is_none(),
            demo: Demo::new(mode),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn priorities(&self) -> OverlayPriorities {
        self.priorities
    }

    fn set_priority(&mut self, value: &str) {
        let Some((group, state @ ("on" | "off"))) = value.split_once(':') else {
            return;
        };
        let setting = match group {
            "recommended" => &mut self.priorities.recommended,
            "optional" => &mut self.priorities.optional,
            "exploration" => &mut self.priorities.exploration,
            _ => return,
        };
        *setting = state == "on";
        let temp = self.priority_path.with_extension("json.tmp");
        let bytes = serde_json::to_vec(&self.priorities).expect("preferences are serializable");
        self.priority_error = fs::write(&temp, bytes)
            .and_then(|_| fs::rename(&temp, &self.priority_path))
            .is_err();
    }

    /// Handle UI actions as state reads from the engine's perspective. Opening
    /// a preview should not interrupt a reply or affect the current character.
    pub fn handle(&mut self, action: &mut Action) -> bool {
        let before = (self.enabled, self.priorities);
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
            Action::OverlayPriority(ref value) => self.set_priority(value),
            _ => return false,
        }
        *action = Action::State;
        before != (self.enabled, self.priorities)
    }

    pub fn describe(
        &mut self,
        (reason, pending, filtered): (&str, usize, usize),
        available: bool,
    ) -> OverlayInfo {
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
            filtered,
            priorities: Some(self.priorities),
            demo: self.demo.status().into(),
            save_error: self.save_error || self.priority_error,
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
        let hidden = controls.describe(("ready", 2, 0), true);
        assert!(!hidden.enabled && !hidden.save_error && hidden.reason == "off");
        let mut other = Controls::new(&path, Mode::Preview);
        assert!(!other.enabled());
        other.handle(&mut Action::Overlay(true));
        assert!(Controls::new(&path, Mode::Preview).enabled());
        assert_eq!(other.describe(("ready", 2, 0), false).reason, "unavailable");
        assert_eq!(fs::read_to_string(&layout).unwrap(), "unchanged");
        fs::remove_file(layout).unwrap();
        fs::remove_dir(&path).unwrap();
        let mut volatile = Controls::new(&path, Mode::Preview);
        volatile.handle(&mut Action::Overlay(false));
        let result = volatile.describe(("waiting", 0, 0), true);
        assert!(result.save_error && !result.enabled);
    }

    #[test]
    fn protocol_preserves_old_daemon_capabilities_and_accepts_the_new_action() {
        let legacy: OverlayInfo = serde_json::from_str(
            r#"{"enabled":true,"reason":"ready","pending":2,"demo":"off","saveError":false}"#,
        )
        .unwrap();
        assert_eq!(legacy.filtered, 0);
        assert!(
            serde_json::to_value(legacy)
                .unwrap()
                .get("priorities")
                .is_none()
        );
        let command =
            serde_json::from_str::<Action>(r#"{"type":"overlay_priority","value":"optional:on"}"#)
                .unwrap();
        assert!(matches!(command, Action::OverlayPriority(s) if s == "optional:on"));
    }

    #[test]
    fn priority_changes_are_independent_persistent_and_separate_from_player_marks() {
        let dir = env::temp_dir().join(format!("cf-filter-{}", getrandom::u64().unwrap()));
        fs::create_dir(&dir).unwrap();
        let mut controls = Controls::new(&dir, Mode::Preview);
        assert_eq!(controls.priorities(), OverlayPriorities::default());
        for value in ["permanent:off", "optional:1", "optional:on:off", ""] {
            assert!(!controls.handle(&mut Action::OverlayPriority(value.into())));
        }
        assert!(!controls.priority_path.exists());
        for value in ["optional:on", "recommended:off", "exploration:on"] {
            let mut action = Action::OverlayPriority(value.into());
            assert!(controls.handle(&mut action));
            assert!(matches!(action, Action::State));
        }
        let mut reopened = Controls::new(&dir, Mode::Preview);
        let summary = reopened.describe(("filtered", 0, 2), true);
        assert!(summary.enabled && !summary.save_error);
        assert_eq!(summary.filtered, 2);
        assert_eq!(
            summary.priorities,
            Some(OverlayPriorities {
                recommended: false,
                optional: true,
                exploration: true,
            })
        );
        fs::write(&reopened.priority_path, b"bad data").unwrap();
        let mut damaged = Controls::new(&dir, Mode::Preview);
        assert_eq!(damaged.priorities(), OverlayPriorities::default());
        assert!(damaged.describe(("waiting", 0, 0), true).save_error);
        fs::remove_file(&reopened.priority_path).unwrap();
        fs::remove_dir(&dir).unwrap();
        assert!(controls.handle(&mut Action::OverlayPriority("optional:off".into())));
        assert!(controls.describe(("waiting", 0, 0), true).save_error);
    }
}
