//! Identify only our own Tauri windows, including when a separate QA session is running.
//! A window property lives with its HWND, so a crashed UI cannot leave a stale window ID.
use std::hash::{DefaultHasher, Hash, Hasher};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    UI::WindowsAndMessaging::{
        EnumWindows, GetPropW, IsIconic, PostMessageW, SW_RESTORE, SW_SHOW, SetForegroundWindow,
        SetPropW, ShowWindowAsync, WM_CLOSE,
    },
};

fn marker() -> Vec<u16> {
    let mut hash = DefaultHasher::new();
    crate::directory().hash(&mut hash);
    format!("Campfire.Workbench.{:016x}\0", hash.finish())
        .encode_utf16()
        .collect()
}

pub fn register(id: isize) -> std::io::Result<()> {
    let hwnd = id as HWND;
    // SAFETY: Win32 copies the property name. The non-owning value is the window itself.
    if unsafe { SetPropW(hwnd, marker().as_ptr(), hwnd) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

struct Search {
    key: Vec<u16>,
    windows: Vec<HWND>,
}
unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
    // SAFETY: EnumWindows is synchronous; the Search stays on its caller's stack.
    let search = unsafe { &mut *(data as *mut Search) };
    if unsafe { GetPropW(hwnd, search.key.as_ptr()) } == hwnd {
        search.windows.push(hwnd);
    }
    1
}

fn windows() -> Vec<HWND> {
    let mut search = Search {
        key: marker(),
        windows: vec![],
    };
    // SAFETY: collect only reads/writes the Search while this call is active.
    unsafe {
        EnumWindows(Some(collect), (&mut search as *mut Search) as LPARAM);
    }
    search.windows
}

pub fn focus() -> bool {
    let Some(hwnd) = windows().first().copied() else {
        return false;
    };
    // SAFETY: enumerated top-level HWNDs. Win32 validates each non-owning handle.
    unsafe {
        ShowWindowAsync(
            hwnd,
            if IsIconic(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(hwnd);
    }
    true
}

pub fn close_all() {
    for hwnd in windows() {
        // SAFETY: use the normal close path; no pointer data is passed asynchronously.
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}
