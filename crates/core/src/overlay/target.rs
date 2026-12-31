//! Only the foreground window, its client rectangle and the executable name are
//! relevant. Toolhelp gives us that name even for a game running elevated.
use std::{env, fs, mem::size_of, path::Path};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, POINT, RECT},
    Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    },
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
    UI::WindowsAndMessaging::{
        GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
    },
};

fn game_name(name: &str) -> bool {
    [
        "PathOfExile_x64.exe",
        "PathOfExile.exe",
        "PathOfExile2.exe",
        "PathOfExile2_x64.exe",
    ]
    .iter()
    .any(|exe| name.eq_ignore_ascii_case(exe))
}

pub(crate) fn is_game(pid: u32) -> bool {
    // SAFETY: reserve the entire SDK structure, including its size field.
    // No game handle, injected code, or game memory is involved.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok != 0 {
            if entry.th32ProcessID == pid {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&v| v == 0)
                    .unwrap_or(entry.szExeFile.len());
                found = game_name(&String::from_utf16_lossy(&entry.szExeFile[..end]));
                break;
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Game,
    Preview,
    Hidden,
}

impl Mode {
    pub fn detect() -> Self {
        // Never bypass the foreground guard for the live user or real game log.
        let mode = match env::var("CAMPFIRE_OVERLAY_PREVIEW").as_deref() {
            Ok("hidden") => Self::Hidden,
            Ok("1") => Self::Preview,
            _ => return Self::Game,
        };
        let (Some(dir), Some(log)) = (
            env::var_os("CAMPFIRE_DATA_DIR"),
            env::var_os("CAMPFIRE_POE2_LOG"),
        ) else {
            return Self::Game;
        };
        if isolated(Path::new(&dir), Path::new(&log)) {
            mode
        } else {
            Self::Game
        }
    }
}

fn isolated(dir: &Path, log: &Path) -> bool {
    let (Ok(dir), Ok(log)) = (fs::canonicalize(dir), fs::canonicalize(log)) else {
        return false;
    };
    log.is_file()
        && log.parent() == Some(dir.as_path())
        && log.file_name().is_some_and(|f| f == "preview.log")
        && env::var_os("LOCALAPPDATA")
            .and_then(|p| fs::canonicalize(Path::new(&p).join("Campfire/v1")).ok())
            .is_none_or(|default| default != dir)
}

pub(crate) struct Target {
    pub mode: Mode,
    last: Option<(HWND, u32, bool)>,
}

impl Target {
    pub fn new(mode: Mode) -> Self {
        Self { mode, last: None }
    }
    pub fn bounds(&mut self, required: Option<u32>) -> Option<RECT> {
        // SAFETY: HWNDs are borrowed for each query. All RECTs and POINTs
        // live on this thread. On any failure or a minimized game, hide.
        unsafe {
            let hwnd = GetForegroundWindow();
            if self.mode != Mode::Game {
                return work_area(std::ptr::null_mut());
            }
            let mut pid = 0;
            if hwnd.is_null()
                || IsIconic(hwnd) != 0
                || GetWindowThreadProcessId(hwnd, &mut pid) == 0
            {
                self.last = None;
                return None;
            }
            if self
                .last
                .is_none_or(|(prev, id, _)| prev != hwnd || id != pid)
            {
                self.last = Some((hwnd, pid, is_game(pid)));
            }
            if !self.last?.2 || required.is_some_and(|id| id != pid) {
                return None;
            }
            let mut rect = RECT::default();
            let mut origin = POINT::default();
            if GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut origin) == 0 {
                return None;
            }
            let work = work_area(hwnd)?;
            let clipped = RECT {
                left: origin.x.max(work.left),
                top: origin.y.max(work.top),
                right: (origin.x + rect.right).min(work.right),
                bottom: (origin.y + rect.bottom).min(work.bottom),
            };
            (clipped.left < clipped.right && clipped.top < clipped.bottom).then_some(clipped)
        }
    }
}

fn work_area(hwnd: HWND) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: NULL selects the primary monitor for QA. Monitor handles are borrowed.
    unsafe {
        let display = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        (GetMonitorInfoW(display, &mut info) != 0).then_some(info.rcWork)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_only_game_executables() {
        assert!(game_name("PathOfExile_x64.exe"));
        assert!(game_name("PATHOFEXILE_X64.EXE"));
        assert!(!game_name("myPathOfExile_x64.exe"));
        assert!(!game_name("PathOfExile_x64.exe.bak"));
        assert!(!game_name("WeGame.exe"));
    }

    #[test]
    fn preview_requires_an_existing_fixture_in_its_own_session() {
        let root = env::temp_dir().join(format!("campfire-checklist-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let log = root.join("preview.log");
        assert!(!isolated(&root, &log));
        fs::write(&log, []).unwrap();
        assert!(isolated(&root, &log));
        assert!(!isolated(root.parent().unwrap(), &log));
        fs::remove_file(log).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
