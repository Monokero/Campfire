//! The popup has no workbench snapshot. Its private pipe is closed with the
//! daemon or game client. Leaving the game hides the panel unless manually
//! pinned. This preserves the player's filters while comparing market listings.
use campfire_protocol::pricing::{PriceUpdate, Shortcut};
use std::sync::Mutex;

#[derive(Default)]
struct View {
    latest: Option<PriceUpdate>,
    away: bool,
    pinned: bool,
}
#[derive(Default)]
pub struct Inbox(Mutex<View>);

pub fn receive(app: tauri::AppHandle) {
    use std::io::{self, BufRead, Read};
    use tauri::Manager;
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = String::new();
            if input.by_ref().take(196_700).read_line(&mut line).is_err() || !line.ends_with('\n') {
                break;
            }
            let Ok(msg) = serde_json::from_str(&line) else {
                break;
            };
            let Ok(mut view) = app.state::<Inbox>().inner().0.lock() else {
                break;
            };
            match msg {
                PriceUpdate::Hide | PriceUpdate::Resume => {
                    view.away = msg == PriceUpdate::Hide;
                    let hide = view.away && !view.pinned;
                    drop(view);
                    if let Some(window) = app.get_webview_window("price") {
                        if hide {
                            let _ = window.hide();
                        } else {
                            #[cfg(windows)]
                            show(&window);
                        }
                    }
                }
                other => view.latest = Some(other),
            }
        }
        app.exit(0);
    });
}

#[tauri::command]
pub fn pin_price(inbox: tauri::State<'_, Inbox>, pinned: bool) -> bool {
    if let Ok(mut view) = inbox.0.lock() {
        view.pinned = pinned;
        return pinned;
    }
    false
}

#[tauri::command]
pub fn expand_price(window: tauri::WebviewWindow, full: bool) {
    if window.label() != "price" {
        return;
    }
    let Ok(size) = window.inner_size() else {
        return;
    };
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    let mut height = (scale * if full { 605. } else { 410. }) as u32;
    if let (Ok(Some(monitor)), Ok(position)) = (window.current_monitor(), window.outer_position()) {
        let area = monitor.work_area();
        height =
            height.min((area.position.y + area.size.height as i32 - position.y).max(160) as u32);
    }
    let _ = window.set_size(tauri::PhysicalSize::new(size.width, height));
}

#[tauri::command]
pub fn price_prefs(value: Option<Shortcut>) -> Result<Shortcut, &'static str> {
    if let Some(key) = value {
        key.save().map_err(|_| "快捷键未能保存，请检查目录权限。")?;
    }
    Ok(Shortcut::load())
}

#[tauri::command]
pub fn close_price(window: tauri::WebviewWindow) {
    if window.label() == "price" {
        let _ = window.close();
    }
}

#[tauri::command]
pub fn move_price(window: tauri::WebviewWindow) {
    if window.label() == "price" {
        let _ = window.start_dragging();
    }
}

#[tauri::command]
pub fn price_next(
    window: tauri::WebviewWindow,
    inbox: tauri::State<'_, Inbox>,
) -> Option<PriceUpdate> {
    if window.label() != "price" {
        return None;
    }
    let mut view = inbox.0.lock().ok()?;
    let message = view.latest.take()?;
    #[cfg(windows)]
    if !view.away {
        show(&window);
    }
    Some(message)
}

// Do not steal the game's keyboard focus while waiting for the player to copy.
#[cfg(windows)]
fn show(window: &tauri::WebviewWindow) {
    if std::env::var_os("CAMPFIRE_DATA_DIR").is_some() {
        return;
    }
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                GetForegroundWindow, GetWindowRect, HWND_TOPMOST, IsWindowVisible, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SetWindowPos,
            },
        },
    };
    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = hwnd.0;
    // SAFETY: all handles are borrowed. The game and monitor rectangles are
    // read-only, and only the explicitly created "price" window is repositioned.
    unsafe {
        if IsWindowVisible(hwnd) != 0 {
            return;
        }
        let game = GetForegroundWindow();
        let monitor = MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut area = RECT::default();
        if game.is_null()
            || GetWindowRect(game, &mut area) == 0
            || GetMonitorInfoW(monitor, &mut info) == 0
        {
            return;
        }
        let screen = info.rcWork;
        let left = area.left.max(screen.left);
        let top = area.top.max(screen.top);
        let width = (area.right.min(screen.right) - left).max(1);
        let height = (area.bottom.min(screen.bottom) - top).max(1);
        let dpi = GetDpiForWindow(game).max(96) as i32;
        let w = (432 * dpi / 96).min(width);
        let h = (605 * dpi / 96).min(height);
        let x = left + ((width - w) * 2 / 5);
        let y = top + (height - h) / 2;
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

#[tauri::command]
pub fn open_market() -> Result<(), &'static str> {
    let explorer =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("未找到系统目录")?)
            .join("explorer.exe");
    std::process::Command::new(explorer)
        .arg("https://poe.game.qq.com/trade2/search/poe2")
        .spawn()
        .map_err(|_| "请手动打开国服网页市集。")?;
    Ok(())
}
