//! Each pin has its own non-activating, always click-through layered HWND.
//! No keyboard or mouse hooks. All HWND/GDI lifetime stays on this thread.
use super::{
    Mode, Shared, Store,
    layout::Area,
    paint::{Dimensions, Surface},
    store::Pin,
};
use crate::overlay::{Target as Game, occupied};
use campfire_protocol::pins::Visibility;
use std::{
    collections::HashMap,
    mem::size_of,
    ptr,
    sync::{
        atomic::Ordering,
        mpsc::{Receiver, RecvTimeoutError, SyncSender},
    },
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MonitorFromPoint, MonitorFromWindow,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                SetThreadDpiAwarenessContext,
            },
            WindowsAndMessaging::*,
        },
    },
    w,
};

const NAME: *const u16 = w!("CampfireReadOnlyPin");
const EX_STYLE: u32 =
    WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW;

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        WM_CLOSE => 0,
        // SAFETY: default dispatch for our own class only.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

struct Registration;
impl Registration {
    fn new() -> Option<Self> {
        // SAFETY: static class name, procedure and borrowed current module.
        unsafe {
            let class = WNDCLASSW {
                hInstance: GetModuleHandleW(ptr::null()),
                lpszClassName: NAME,
                lpfnWndProc: Some(procedure),
                ..Default::default()
            };
            if RegisterClassW(&class) != 0 {
                Some(Self)
            } else {
                None
            }
        }
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: all pin windows have gone out of scope first.
        unsafe {
            UnregisterClassW(NAME, GetModuleHandleW(ptr::null()));
        }
    }
}

struct Window {
    hwnd: HWND,
    surface: Option<(Dimensions, Surface)>,
    shown: Option<(Area, u8)>,
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: this thread created the window and owns its only handle.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

impl Window {
    fn new(bounds: Area) -> Option<Self> {
        // SAFETY: hidden at creation, no owner, no external memory supplied.
        let hwnd = unsafe {
            CreateWindowExW(
                EX_STYLE,
                NAME,
                w!("篝火 · 图文贴屏"),
                WS_POPUP,
                bounds.x,
                bounds.y,
                1,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        (!hwnd.is_null()).then(|| Self {
            hwnd,
            surface: None,
            shown: None,
        })
    }

    fn display(
        &mut self,
        pin: &mut Pin,
        bounds: Area,
        reserved: &mut Vec<Area>,
        hidden: bool,
    ) -> Visibility {
        // SAFETY: query the target display using its work rectangle. Only the
        // pin window itself is moved. Re-measure after crossing a DPI boundary.
        let dpi = unsafe {
            let center = POINT {
                x: bounds.x + bounds.width / 2,
                y: bounds.y + bounds.height / 2,
            };
            if MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST)
                != MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST)
            {
                self.shown = None;
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    center.x,
                    center.y,
                    1,
                    1,
                    SWP_NOACTIVATE | SWP_HIDEWINDOW,
                );
            }
            (GetDpiForWindow(self.hwnd) as i32).clamp(96, 480)
        };
        let key = Dimensions::measure(&pin.content, bounds, dpi, pin.style, reserved);
        if self.surface.as_ref().is_none_or(|(k, _)| *k != key) {
            self.shown = None;
            let Some(surface) = Surface::draw(&pin.content, key) else {
                return Visibility::Failed;
            };
            self.surface = Some((key, surface));
        }
        let Some((_, surface)) = self.surface.as_ref() else {
            return Visibility::Failed;
        };
        pin.shortened = surface.shortened;
        let Some(place) = bounds.place(surface.width, surface.height, dpi, pin.style, reserved)
        else {
            self.shown = None;
            // SAFETY: explicitly hide any old location when the game shrinks.
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            return Visibility::Crowded;
        };
        let alpha = ((u16::from(pin.style.opacity) * 255 + 50) / 100) as u8;
        if self.shown != Some((place, alpha)) {
            let dst = POINT {
                x: place.x,
                y: place.y,
            };
            let size = SIZE {
                cx: place.width,
                cy: place.height,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let flags = SWP_NOACTIVATE
                | SWP_NOMOVE
                | SWP_NOSIZE
                | if hidden {
                    SWP_HIDEWINDOW
                } else {
                    SWP_SHOWWINDOW
                };
            // SAFETY: update from the private premultiplied DIB. Keep our
            // window lifetime, Z-order, and activation independent of the game.
            unsafe {
                if UpdateLayeredWindow(
                    self.hwnd,
                    ptr::null_mut(),
                    &dst,
                    &size,
                    surface.dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                ) == 0
                    || SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags) == 0
                {
                    return Visibility::Failed;
                }
            }
            self.shown = Some((place, alpha));
        }
        reserved.push(place);
        Visibility::Visible
    }
}

fn desktop(anchor: Option<[i32; 2]>) -> Option<Area> {
    let [x, y] = anchor.unwrap_or_default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: select the closest surviving display. No other application or
    // its foreground window is inspected for desktop pins.
    unsafe {
        let handle = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        (GetMonitorInfoW(handle, &mut monitor) != 0).then_some(monitor.rcWork.into())
    }
}

#[derive(Default)]
struct Deck(HashMap<u32, Window>);
impl Deck {
    fn draw(
        &mut self,
        store: &mut Store,
        game: Option<Area>,
        checklist: Option<Area>,
        hidden: bool,
    ) {
        let mut reserved: Vec<_> = checklist.into_iter().collect();
        // Reserve hand-picked anchors before automatic placements. Within
        // each group the newest pin gets the first choice of available space.
        if game.is_none() {
            store.leave_game();
        }
        for automatic in [false, true] {
            for pin in store
                .items
                .iter_mut()
                .rev()
                .chain(store.notice.iter_mut())
                .chain(store.tactic.iter_mut())
            {
                if pin.visibility == Visibility::Hidden || pin.style.auto_game() != automatic {
                    continue;
                }
                let work = game.or_else(|| {
                    if pin.style.desktop && !hidden {
                        desktop(pin.anchor)
                    } else {
                        None
                    }
                });
                let Some(bounds) = work else {
                    pin.visibility = Visibility::Waiting;
                    continue;
                };
                let win = match self.0.entry(pin.id) {
                    std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        let Some(window) = Window::new(bounds) else {
                            pin.visibility = Visibility::Failed;
                            continue;
                        };
                        slot.insert(window)
                    }
                };
                pin.visibility = win.display(pin, bounds, &mut reserved, hidden);
            }
        }
        self.0.retain(|id, _| {
            store
                .items
                .iter()
                .chain(store.notice.iter())
                .chain(store.tactic.iter())
                .any(|p| {
                    p.id == *id && matches!(p.visibility, Visibility::Visible | Visibility::Crowded)
                })
        });
    }
}

pub(super) fn run(mode: Mode, owner: Shared, rx: Receiver<()>, ready: SyncSender<()>) {
    // SAFETY: this thread exclusively owns its DPI context, class and windows.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let Some(_class) = Registration::new() else {
        return;
    };
    let mut target = Game::new(mode);
    let mut deck = Deck::default();
    let _ = ready.send(());
    while !owner.stopped.load(Ordering::Acquire) {
        // SAFETY: no callbacks retain the MSG. All messages belong to this thread.
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return;
                }
                DispatchMessageW(&msg);
            }
        }
        let Ok(mut store) = owner.store.lock() else {
            return;
        };
        store.expire(Instant::now());
        let game = if !store.active() {
            None
        } else if mode == Mode::Hidden {
            // Strictly isolated hidden QA uses synthetic client dimensions.
            Some(Area {
                x: 0,
                y: 0,
                width: 1366,
                height: 768,
            })
        } else {
            target.bounds(None).map(Area::from)
        };
        deck.draw(
            &mut store,
            game,
            occupied().map(Area::from),
            mode == Mode::Hidden,
        );
        let wait = store.next_wait(Instant::now());
        drop(store);
        owner.rendered.notify_all();
        match wait {
            Some(time) if matches!(rx.recv_timeout(time), Err(RecvTimeoutError::Disconnected)) => {
                break;
            }
            None if rx.recv().is_err() => break,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
