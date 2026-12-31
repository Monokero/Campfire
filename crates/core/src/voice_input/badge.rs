//! Small per-session game status, independent of the map checklist and WebView.
use std::{
    ptr,
    sync::mpsc::{self, SyncSender, TrySendError},
    thread,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::*,
        },
    },
    w,
};

struct Message {
    game: usize,
    text: String,
}
pub struct Badge {
    send: SyncSender<Message>,
    last: String,
}

impl Badge {
    pub fn start() -> Option<Self> {
        let (send, rx) = mpsc::sync_channel::<Message>(3);
        let (signal, ready) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("campfire-mic-status".into())
            .spawn(move || {
                // SAFETY: window, message pump and all GDI lifetime stay on this thread.
                unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                    let class = WNDCLASSW {
                        hInstance: GetModuleHandleW(ptr::null()),
                        lpszClassName: w!("CampfireMicBadge"),
                        lpfnWndProc: Some(paint),
                        ..Default::default()
                    };
                    RegisterClassW(&class);
                    let window = CreateWindowExW(
                        WS_EX_TOPMOST
                            | WS_EX_NOACTIVATE
                            | WS_EX_TOOLWINDOW
                            | WS_EX_LAYERED
                            | WS_EX_TRANSPARENT,
                        class.lpszClassName,
                        w!(""),
                        WS_POPUP,
                        0,
                        0,
                        1,
                        1,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        class.hInstance,
                        ptr::null(),
                    );
                    if window.is_null() {
                        return;
                    }
                    SetLayeredWindowAttributes(window, 0, 230, LWA_ALPHA);
                    let _ = signal.send(());
                    let mut msg = MSG::default();
                    let mut game = 0;
                    loop {
                        while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                            DispatchMessageW(&msg);
                        }
                        match rx.recv_timeout(Duration::from_millis(90)) {
                            Ok(current) => {
                                game = current.game;
                                if game == 0 {
                                    ShowWindow(window, SW_HIDE);
                                    continue;
                                }
                                let mut bounds = RECT::default();
                                if GetWindowRect(game as HWND, &mut bounds) == 0
                                    || GetForegroundWindow() as usize != game
                                {
                                    ShowWindow(window, SW_HIDE);
                                    continue;
                                }
                                let w = (bounds.right - bounds.left - 16).clamp(80, 356);
                                let title =
                                    current.text.encode_utf16().chain([0]).collect::<Vec<u16>>();
                                SetWindowTextW(window, title.as_ptr());
                                SetWindowPos(
                                    window,
                                    HWND_TOPMOST,
                                    (bounds.right + bounds.left - w) / 2,
                                    bounds.top + 32,
                                    w,
                                    31,
                                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                );
                                InvalidateRect(window, ptr::null(), 0);
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if game != 0 && GetForegroundWindow() as usize != game {
                                    ShowWindow(window, SW_HIDE);
                                    game = 0
                                }
                            }
                        }
                    }
                    DestroyWindow(window);
                    UnregisterClassW(class.lpszClassName, class.hInstance);
                }
            })
            .ok()?;
        ready.recv_timeout(Duration::from_millis(700)).ok()?;
        Some(Self {
            send,
            last: String::new(),
        })
    }
    pub fn show(&mut self, text: String) -> bool {
        if self.last == text {
            return true;
        }
        // SAFETY: foreground handle is borrowed, never used to interact with the game.
        let game = if text.is_empty() {
            0
        } else {
            unsafe { GetForegroundWindow() as usize }
        };
        match self.send.try_send(Message {
            game,
            text: text.clone(),
        }) {
            Ok(()) => {
                self.last = text;
                true
            }
            Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

unsafe extern "system" fn paint(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: WM_PAINT owns a valid window handle. Restore/delete all GDI objects.
    unsafe {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                GetClientRect(hwnd, &mut r);
                let brush = CreateSolidBrush(0x242322);
                FillRect(dc, &r, brush);
                DeleteObject(brush);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, 0xb4e4ff);
                let font = CreateFontW(
                    -15,
                    0,
                    0,
                    0,
                    500,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    w!("Microsoft YaHei UI"),
                );
                let old = SelectObject(dc, font);
                let mut label = [0u16; 160];
                let n = GetWindowTextW(hwnd, label.as_mut_ptr(), 160);
                DrawTextW(
                    dc,
                    label.as_mut_ptr(),
                    n,
                    &mut r,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                SelectObject(dc, old);
                DeleteObject(font);
                EndPaint(hwnd, &ps);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
