//! The notification icon belongs to the independent daemon, not the WebView.
//! Keep Win32's modal popup loop off the timer / log-watching thread.
use campfire_protocol::{Action, desktop, invoke};
use std::{
    env,
    process::{Child, Command},
    ptr,
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, TranslateMessage, WM_APP, WM_QUIT,
    },
};

const UPDATE: u32 = WM_APP + 1;
const ICON_ID: u16 = 32512; // tauri-winres::set_icon
pub struct Tray {
    thread_id: u32,
    muted: bool,
    available: bool,
    stopped: mpsc::Receiver<()>,
}

impl Tray {
    pub fn start(muted: bool, demo: bool, pins: Option<crate::pins::TrayControl>) -> Option<Self> {
        let (ready, started) = mpsc::channel();
        let (finished, stopped) = mpsc::channel();
        thread::Builder::new()
            .name("campfire-tray".into())
            .spawn(move || {
                if let Err(err) = run(ready, muted, demo, pins) {
                    eprintln!("Notification area: {err}");
                }
                let _ = finished.send(());
            })
            .ok()?;
        let thread_id = started.recv_timeout(Duration::from_secs(2)).ok()?;
        Some(Self {
            thread_id,
            muted,
            available: false,
            stopped,
        })
    }
    pub fn sync(&mut self, muted: bool, available: bool) {
        if self.muted != muted || self.available != available {
            // SAFETY: the recipient created its message queue before sending ready.
            if unsafe {
                PostThreadMessageW(
                    self.thread_id,
                    UPDATE,
                    usize::from(muted),
                    available as isize,
                )
            } != 0
            {
                self.muted = muted;
                self.available = available;
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: WM_QUIT carries no borrowed data. Dropping the tray on its own
        // thread removes the icon. A menu left open must not prevent daemon exit.
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        let _ = self.stopped.recv_timeout(Duration::from_millis(600));
    }
}

pub(crate) fn open(launched: &mut Option<Child>) -> std::io::Result<()> {
    if desktop::focus() {
        return Ok(());
    }
    // Coalesce clicks while WebView2 is still starting, even on a slow disk.
    if let Some(ui) = launched
        && ui.try_wait()?.is_none()
    {
        return Ok(());
    }
    let mut exe = env::current_exe()?;
    exe.set_file_name("campfire.exe");
    *launched = Some(Command::new(exe).spawn()?);
    Ok(())
}

fn labels(muted: bool) -> (&'static str, &'static str) {
    if muted {
        ("恢复主动提醒", "篝火 · 已静音")
    } else {
        ("静音主动提醒", "篝火 · Campfire")
    }
}

// Unsigned binaries cannot reuse a notification GUID across executable paths.
// Use a version-independent UUIDv8 per canonical path and role. Explorer can
// keep promotion for an in-place update; a parallel copy never claims it.
fn identity(exe: &std::path::Path, role: &str) -> u128 {
    use sha2::{Digest, Sha256};
    use std::os::windows::ffi::OsStrExt;
    let mut hash = Sha256::new();
    hash.update(b"Campfire/Windows/Tray/v1\0");
    hash.update(role.as_bytes());
    hash.update([0]);
    for c in exe.as_os_str().to_ascii_lowercase().encode_wide() {
        hash.update(c.to_le_bytes());
    }
    let mut bytes: [u8; 16] = hash.finalize()[..16].try_into().unwrap();
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    u128::from_be_bytes(bytes)
}

fn run(
    ready: Sender<u32>,
    mut muted: bool,
    demo: bool,
    pins: Option<crate::pins::TrayControl>,
) -> Result<(), Box<dyn std::error::Error>> {
    let title = if demo {
        "清单演示 · 独立档案"
    } else {
        "打开篝火"
    };
    let tooltip = |muted| {
        if demo {
            "篝火 · 清单演示（独立档案）"
        } else {
            labels(muted).1
        }
    };
    let show = MenuItem::new(title, !demo, None);
    let toggle = MenuItem::new(labels(muted).0, true, None);
    let fold_pins = MenuItem::new("收起全部贴条", pins.is_some(), None);
    let microphone = MenuItem::new("关闭语音输入", !demo, None);
    let exit = MenuItem::new(
        if demo {
            "结束清单演示"
        } else {
            "完全退出篝火"
        },
        true,
        None,
    );
    let menu = if demo {
        Menu::with_items(&[&show, &PredefinedMenuItem::separator(), &exit])?
    } else {
        Menu::with_items(&[
            &show,
            &toggle,
            &fold_pins,
            &microphone,
            &PredefinedMenuItem::separator(),
            &exit,
        ])?
    };
    let exe = env::current_exe()?.canonicalize()?;
    let role = if demo {
        "demo"
    } else if env::var_os("CAMPFIRE_DATA_DIR").is_some() {
        "isolated"
    } else {
        "main"
    };
    let tray = TrayIconBuilder::new()
        .with_guid(identity(&exe, role))
        .with_tooltip(tooltip(muted))
        .with_icon(Icon::from_resource(ICON_ID, Some((32, 32)))?)
        .with_menu_on_left_click(demo)
        .with_menu_on_right_click(true)
        .with_menu(Box::new(menu))
        .build()?;
    // SAFETY: the tray has created its Win32 window on this thread.
    ready.send(unsafe { GetCurrentThreadId() })?;
    let mut launched = None;
    let mut msg = MSG::default();
    // SAFETY: MSG lives through translation and dispatch. Null HWND receives
    // this thread's own window and thread messages, including WM_QUIT.
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        if msg.hwnd.is_null() && msg.message == UPDATE {
            muted = msg.wParam != 0;
            toggle.set_text(labels(muted).0);
            let available = msg.lParam != 0;
            show.set_text(if available {
                "打开篝火 · 新版已下载"
            } else {
                title
            });
            tray.set_tooltip(Some(if available {
                "篝火 · 新版已下载，打开后可更新"
            } else {
                tooltip(muted)
            }))?;
            continue;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        for event in TrayIconEvent::receiver().try_iter() {
            if !demo
                && matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                )
            {
                let _ = open(&mut launched);
            }
        }
        for event in MenuEvent::receiver().try_iter() {
            if !demo && event.id() == show.id() {
                let _ = open(&mut launched);
            } else if !demo && event.id() == fold_pins.id() {
                if let Some(pins) = &pins {
                    pins.hide_all();
                }
            } else if !demo && event.id() == toggle.id() {
                let _ = invoke(if muted { Action::Unmute } else { Action::Mute });
            } else if !demo && event.id() == microphone.id() {
                use campfire_protocol::voice_input::{self, Control};
                let _ = voice_input::invoke(String::new(), Control::Stop);
            } else if event.id() == exit.id() && invoke(Action::Stop).is_ok() {
                desktop::close_all();
                return Ok(());
            }
        }
    }
    Ok(())
}

#[test]
fn stable_per_install_and_role() {
    use std::path::Path;
    let here = Path::new(r"C:\Apps\Campfire\campfire-core.exe");
    let guid = identity(here, "main");
    assert_eq!(
        guid,
        identity(Path::new(r"c:\apps\campfire\CAMPFIRE-CORE.EXE"), "main")
    );
    assert_ne!(
        guid,
        identity(Path::new(r"D:\backup\campfire-core.exe"), "main")
    );
    assert_ne!(guid, identity(here, "demo"));
    assert_ne!(guid, identity(here, "isolated"));
}
