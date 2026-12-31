//! Small, non-activating native checklist. Its message pump, hit testing and
//! painting stay separate from both the game watcher and the Tauri workbench.
mod access;
mod paint;
mod target;
pub use access::Controls;
pub(crate) use target::is_game;

use crate::journal::{ChecklistToken, MapChecklist};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    fs,
    mem::size_of,
    ptr,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::{Duration, Instant},
};
pub(crate) use target::Mode;
pub(crate) use target::Target;

// Expose only the occupied physical rectangle to the non-interactive pins.
// No external HWND lookup, click tokens or checklist content.
static OCCUPIED: std::sync::Mutex<Option<RECT>> = std::sync::Mutex::new(None);

pub(crate) fn occupied() -> Option<RECT> {
    *OCCUPIED.lock().ok()?
}

fn reserve(frame: Option<Frame>) {
    if let Ok(mut area) = OCCUPIED.lock() {
        *area = frame.map(|f| RECT {
            left: f.x,
            top: f.y,
            right: f.x + f.width,
            bottom: f.y + f.height,
        });
    }
}
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, CreateRoundRectRgn, DeleteObject, EndPaint, HDC, InvalidateRect,
            PAINTSTRUCT, SetWindowRgn,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                SetThreadDpiAwarenessContext,
            },
            Input::KeyboardAndMouse::{
                GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
            },
            WindowsAndMessaging::*,
        },
    },
    w,
};

const WIDTH: i32 = 224;
const HEADER: i32 = 32;
const ROW: i32 = 26;
const BOTTOM: i32 = 4;
const WM_MOUSELEAVE: u32 = 0x02a3;
const SETTINGS: &str = "checklist-window-v1.json";

#[derive(Clone, PartialEq, Eq)]
enum Content {
    Checklist(MapChecklist),
    Notice(&'static str),
}

pub struct Overlay {
    worker: thread::JoinHandle<()>,
    tx: Sender<Option<Content>>,
    pub clicks: Receiver<ChecklistToken>,
    last: Option<Content>,
    target: Target,
}

impl Overlay {
    pub fn start(mode: Mode) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let (out, clicks) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("campfire-checklist".into())
            .spawn(move || {
                let panel = Panel::new(rx, out, mode);
                run(panel);
            })
            .ok()?;
        Some(Self {
            worker,
            tx,
            clicks,
            last: None,
            target: Target::new(mode),
        })
    }

    pub fn available(&self) -> bool {
        !self.worker.is_finished()
    }

    pub fn foreground(&mut self) -> bool {
        self.available() && self.target.bounds(None).is_some()
    }

    pub fn sync(&mut self, map: Option<MapChecklist>, notice: Option<&'static str>) {
        let content = map
            .map(Content::Checklist)
            .or_else(|| notice.map(Content::Notice));
        if self.last != content {
            self.last = content;
            let _ = self.tx.send(self.last.clone());
        }
    }
}

// Store the anchor in fractions of the available travel, not desktop pixels.
// Moving the game to another display or shrinking it cannot strand the panel.
#[derive(Deserialize, Serialize)]
struct Preferences {
    x: f64,
    y: f64,
    folded: bool,
}

impl Preferences {
    fn load() -> Self {
        fs::read(campfire_protocol::directory().join(SETTINGS))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or(Self {
                x: 0.015,
                y: 0.22,
                folded: false,
            })
    }
    fn save(&self) {
        if let Ok(data) = serde_json::to_vec(self) {
            let _ = fs::write(campfire_protocol::directory().join(SETTINGS), data);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Header,
    Row(usize),
}

struct Press {
    hit: Hit,
    start: POINT,
    dragging: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Frame {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    dpi: i32,
}

fn px(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

impl Frame {
    fn fit(work: RECT, dpi: i32, rows: usize, prefs: &Preferences) -> Option<Self> {
        let width = px(WIDTH, dpi);
        let height = px(
            HEADER
                + if prefs.folded || rows == 0 {
                    0
                } else {
                    ROW * rows as i32 + BOTTOM
                },
            dpi,
        );
        let dx = work.right - work.left - width;
        let dy = work.bottom - work.top - height;
        if dx < 0 || dy < 0 {
            return None;
        }
        Some(Self {
            x: work.left + (prefs.x.clamp(0.0, 1.0) * dx as f64).round() as i32,
            // Keep the title stable when rows vanish or the user folds the panel.
            y: work.top
                + ((prefs.y.clamp(0.0, 1.0) * (work.bottom - work.top) as f64).round() as i32)
                    .min(dy),
            width,
            height,
            dpi,
        })
    }
    fn hit(self, pt: POINT, rows: usize) -> Option<Hit> {
        if !(0..self.width).contains(&pt.x) || !(0..self.height).contains(&pt.y) {
            return None;
        }
        if pt.y < px(HEADER, self.dpi) {
            return Some(Hit::Header);
        }
        (0..rows)
            .find(|&n| pt.y < px(HEADER + (n as i32 + 1) * ROW, self.dpi))
            .map(Hit::Row)
    }
}

struct Panel {
    rx: Receiver<Option<Content>>,
    tx: Sender<ChecklistToken>,
    map: Option<Content>,
    target: Target,
    prefs: Preferences,
    frame: Option<Frame>,
    hover: Option<Hit>,
    press: Option<Press>,
    clicked: Option<(Hit, Instant)>,
}

impl Panel {
    fn new(rx: Receiver<Option<Content>>, tx: Sender<ChecklistToken>, mode: Mode) -> Self {
        Self {
            rx,
            tx,
            map: None,
            target: Target::new(mode),
            prefs: Preferences::load(),
            frame: None,
            hover: None,
            press: None,
            clicked: None,
        }
    }

    fn tick(&mut self, hwnd: HWND) {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                Ok(map) => {
                    self.map = map;
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // SAFETY: this is our own UI thread.
                    unsafe { PostQuitMessage(0) };
                    return;
                }
            }
        }
        if changed {
            self.cancel(hwnd);
            self.hover = None;
            // Click through a layered notice. Only checklist rows and their
            // title bar should ever intercept the player's mouse.
            // SAFETY: this is the owned panel window on its UI thread.
            unsafe {
                let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                let next = if matches!(self.map, Some(Content::Notice(_))) {
                    style | WS_EX_TRANSPARENT
                } else {
                    style & !WS_EX_TRANSPARENT
                };
                if style != next {
                    SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
                }
            }
        }
        self.layout(hwnd, changed);
    }

    fn layout(&mut self, hwnd: HWND, dirty: bool) {
        // SAFETY: every operation concerns our own HWND. Never activate it
        // or change the size, z-order or focus of the foreground game.
        unsafe {
            let next = self.map.as_ref().and_then(|map| {
                let work = self.target.bounds(match map {
                    Content::Checklist(list) => list.client,
                    Content::Notice(_) => None,
                })?;
                Frame::fit(
                    work,
                    GetDpiForWindow(hwnd).max(96) as i32,
                    match map {
                        Content::Checklist(map) => map.rows.len(),
                        Content::Notice(_) => 0,
                    },
                    &self.prefs,
                )
            });
            let Some(frame) = next else {
                if self.frame.take().is_some() {
                    reserve(None);
                    self.cancel(hwnd);
                    self.hover = None;
                    ShowWindow(hwnd, SW_HIDE);
                    if self.target.mode == Mode::Hidden {
                        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 1, 1, SWP_NOACTIVATE);
                    }
                }
                return;
            };
            let moved = self.frame != next;
            let resized = self
                .frame
                .is_none_or(|old| old.width != frame.width || old.height != frame.height);
            self.frame = next;
            if moved {
                reserve(next);
                let mut flags = SWP_NOACTIVATE;
                if self.target.mode != Mode::Hidden {
                    flags |= SWP_SHOWWINDOW;
                }
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    frame.x,
                    frame.y,
                    frame.width,
                    frame.height,
                    flags,
                );
                if resized {
                    let r = px(16, frame.dpi);
                    let region = CreateRoundRectRgn(0, 0, frame.width + 1, frame.height + 1, r, r);
                    // SetWindowRgn takes ownership on success only.
                    if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
                        DeleteObject(region);
                    }
                }
            }
            if dirty || resized {
                if self.target.mode == Mode::Hidden {
                    if let Some(map) = &self.map {
                        paint::draw(
                            ptr::null_mut(),
                            frame,
                            map,
                            self.prefs.folded,
                            self.hover,
                            self.target.mode,
                        );
                    }
                } else {
                    InvalidateRect(hwnd, ptr::null(), 0);
                }
            }
        }
    }

    fn cancel(&mut self, hwnd: HWND) {
        self.press = None;
        // SAFETY: give up capture only if it belongs to this panel.
        unsafe {
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
        }
    }

    fn mouse(&mut self, hwnd: HWND, msg: u32, keys: WPARAM, pos: LPARAM) {
        let (Some(frame), Some(Content::Checklist(map))) = (self.frame, &self.map) else {
            return;
        };
        let pt = POINT {
            x: pos as i16 as i32,
            y: (pos >> 16) as i16 as i32,
        };
        let client = map.client;
        let hit = frame.hit(pt, map.rows.len());
        match msg {
            WM_LBUTTONDOWN => {
                if let Some(hit) = hit
                    && self.target.bounds(client).is_some()
                {
                    self.press = Some(Press {
                        hit,
                        start: pt,
                        dragging: false,
                    });
                    // SAFETY: only for the duration of our own left press.
                    if self.target.mode != Mode::Hidden {
                        unsafe {
                            SetCapture(hwnd);
                        }
                    }
                }
            }
            WM_MOUSEMOVE => {
                if let Some(press) = &mut self.press {
                    if keys & 1 == 0 {
                        self.cancel(hwnd);
                        return;
                    }
                    if press.hit == Hit::Header
                        && let Some(work) = self.target.bounds(client)
                    {
                        let dx = pt.x - press.start.x;
                        let dy = pt.y - press.start.y;
                        if dx.abs().max(dy.abs()) >= px(4, frame.dpi) {
                            press.dragging = true;
                        }
                        if press.dragging {
                            let room_x = (work.right - work.left - frame.width).max(1);
                            let room_y = (work.bottom - work.top).max(1);
                            self.prefs.x =
                                ((frame.x + dx - work.left) as f64 / room_x as f64).clamp(0., 1.);
                            self.prefs.y =
                                ((frame.y + dy - work.top) as f64 / room_y as f64).clamp(0., 1.);
                            self.layout(hwnd, false);
                            return;
                        }
                    }
                }
                if self.hover != hit {
                    self.hover = hit;
                    let mut tracking = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: stack-owned TRACKMOUSEEVENT, valid for this call.
                    unsafe {
                        TrackMouseEvent(&mut tracking);
                        InvalidateRect(hwnd, ptr::null(), 0);
                    }
                }
            }
            WM_LBUTTONUP => {
                let Some(press) = self.press.take() else {
                    return;
                };
                self.cancel(hwnd);
                if press.dragging {
                    self.prefs.save();
                    return;
                }
                if hit != Some(press.hit) || self.target.bounds(client).is_none() {
                    return;
                }
                // Do not accidentally undo a freshly checked row on double-click.
                if self.clicked.is_some_and(|(last, when)| {
                    last == press.hit && when.elapsed() < Duration::from_millis(320)
                }) {
                    return;
                }
                self.clicked = Some((press.hit, Instant::now()));
                match press.hit {
                    Hit::Header => {
                        self.prefs.folded = !self.prefs.folded;
                        self.layout(hwnd, true);
                        self.prefs.save();
                    }
                    Hit::Row(index) => {
                        if let Some(Content::Checklist(map)) = &self.map
                            && let Some(row) = map.rows.get(index)
                        {
                            let _ = self.tx.send(row.token.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn draw(&self, dc: HDC) {
        if !dc.is_null()
            && let (Some(frame), Some(map)) = (self.frame, &self.map)
        {
            paint::draw(
                dc,
                frame,
                map,
                self.prefs.folded,
                self.hover,
                self.target.mode,
            );
        }
    }
}

// Only the window thread accesses this storage. No pointers, GTK/Tauri event
// loop, or foreign data are passed through custom Win32 messages.
thread_local! { static PANEL: RefCell<Option<Panel>> = const {RefCell::new(None)}; }

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: dispatch consumes only Win32's normal window-procedure arguments.
    // Calls such as SetWindowPos may dispatch nested events synchronously.
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_ERASEBKGND => return 1,
            WM_CLOSE => return 0,
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            WM_TIMER | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE
            | WM_CANCELMODE | WM_CAPTURECHANGED | WM_PAINT | WM_PRINTCLIENT => {
                PANEL.with(|cell| {
                    let Ok(mut slot) = cell.try_borrow_mut() else {
                        return;
                    };
                    let Some(panel) = slot.as_mut() else {
                        return;
                    };
                    match msg {
                        WM_TIMER => panel.tick(hwnd),
                        WM_PAINT => {
                            let mut ps = PAINTSTRUCT::default();
                            panel.draw(BeginPaint(hwnd, &mut ps));
                            EndPaint(hwnd, &ps);
                        }
                        WM_PRINTCLIENT => panel.draw(wp as HDC),
                        WM_MOUSELEAVE => {
                            panel.hover = None;
                            InvalidateRect(hwnd, ptr::null(), 0);
                        }
                        WM_CANCELMODE | WM_CAPTURECHANGED => panel.cancel(hwnd),
                        _ => panel.mouse(hwnd, msg, wp, lp),
                    }
                });
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn run(panel: Panel) {
    // SAFETY: class, window and timer are created and destroyed on this thread.
    // All names are static UTF-16 strings. No user or game window is subclassed.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: w!("CampfireChecklist"),
            lpfnWndProc: Some(procedure),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_HAND),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            class.lpszClassName,
            w!("篝火 · 当前地图"),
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
        if hwnd.is_null() {
            return;
        }
        PANEL.with(|cell| {
            cell.replace(Some(panel));
        });
        SetLayeredWindowAttributes(hwnd, 0, 243, LWA_ALPHA);
        if SetTimer(hwnd, 1, 90, None) != 0 {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        DestroyWindow(hwnd);
        reserve(None);
        PANEL.with(|cell| {
            cell.replace(None);
        });
        UnregisterClassW(class.lpszClassName, class.hInstance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_does_not_jump_when_rows_change() {
        let work = RECT {
            left: 60,
            top: 20,
            right: 1540,
            bottom: 880,
        };
        let mut prefs = Preferences {
            x: 0.87,
            y: 0.77,
            folded: false,
        };
        let full = Frame::fit(work, 144, 2, &prefs).unwrap();
        let one = Frame::fit(work, 144, 1, &prefs).unwrap();
        prefs.folded = true;
        let bar = Frame::fit(work, 144, 2, &prefs).unwrap();
        assert_eq!((full.x, full.y), (one.x, one.y));
        assert_eq!((full.x, full.y), (bar.x, bar.y));
    }

    #[test]
    fn expanded_checklist_keeps_every_row_clickable_inside_the_game() {
        use crate::{engine::Adapter, poe2::Poe2};
        let max_rows = Poe2.atlas().max_rows();
        assert!(max_rows >= 3);
        let work = RECT {
            left: 40,
            top: 30,
            right: 1320,
            bottom: 750,
        };
        let prefs = Preferences {
            x: 1.,
            y: 1.,
            folded: false,
        };
        for dpi in [96, 120, 144, 168, 192] {
            for count in 3..=max_rows {
                let frame = Frame::fit(work, dpi, count, &prefs).unwrap();
                assert_eq!(frame.x + frame.width, work.right);
                assert_eq!(frame.y + frame.height, work.bottom);
                for i in 0..count {
                    let pt = POINT {
                        x: px(18, dpi),
                        y: px(HEADER + ROW * i as i32 + ROW / 2, dpi),
                    };
                    assert_eq!(frame.hit(pt, count), Some(Hit::Row(i)));
                }
                assert_eq!(
                    frame.hit(
                        POINT {
                            x: 5,
                            y: frame.height - 1
                        },
                        count
                    ),
                    None
                );
            }
        }
    }

    #[test]
    fn clamp_to_game_on_negative_coordinates_and_scaled_displays() {
        let area = RECT {
            left: -1920,
            top: -180,
            right: 0,
            bottom: 820,
        };
        for dpi in [96, 120, 144, 168, 192] {
            let mut prefs = Preferences {
                x: -1.0,
                y: 3.0,
                folded: false,
            };
            let f = Frame::fit(area, dpi, 2, &prefs).unwrap();
            assert_eq!(f.x, area.left);
            assert_eq!(f.y + f.height, area.bottom);
            assert_eq!(
                f.hit(
                    POINT {
                        x: 5,
                        y: px(33, dpi)
                    },
                    2
                ),
                Some(Hit::Row(0))
            );
            assert_eq!(
                f.hit(
                    POINT {
                        x: 5,
                        y: px(65, dpi)
                    },
                    2
                ),
                Some(Hit::Row(1))
            );
            prefs.folded = true;
            let closed = Frame::fit(area, dpi, 2, &prefs).unwrap();
            assert_eq!(closed.height, px(HEADER, dpi));
            assert_eq!(
                closed.hit(
                    POINT {
                        x: 5,
                        y: px(33, dpi)
                    },
                    2
                ),
                None
            );
        }
        let normal = Preferences {
            x: 0.0,
            y: 0.0,
            folded: false,
        };
        assert!(Frame::fit(RECT::default(), 96, 2, &normal).is_none());
    }
}
