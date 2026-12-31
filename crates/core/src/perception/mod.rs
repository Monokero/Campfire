//! Explicit handoff only. No screen API, capture stream, clipboard listener,
//! hook, simulated input, snapshots containing equipment or autonomous actions.
mod gesture;
mod item;
mod store;
use crate::price_key::{pid, pressed, read_once};
use campfire_protocol::perception::{
    Control, SNIP, SNIP_FAILED, STALE, Signal, Source, Status, UNAVAILABLE,
};
use gesture::{Action, Clipboard, Gesture, Keys, Window, deliver};
use std::{
    ptr,
    sync::{Arc, Mutex},
    time::Instant,
};
use store::Store;
use windows_sys::{
    Win32::{
        Foundation::HWND,
        System::DataExchange::{GetClipboardOwner, GetClipboardSequenceNumber},
        UI::{
            Input::KeyboardAndMouse::{
                VK_C, VK_CONTROL, VK_LWIN, VK_MENU, VK_Q, VK_RWIN, VK_SHIFT,
            },
            Shell::ShellExecuteW,
            WindowsAndMessaging::{GetForegroundWindow, IsIconic, IsWindowVisible, SW_SHOWNORMAL},
        },
    },
    w,
};

pub struct Controller(Arc<Mutex<Store>>);

impl Controller {
    pub fn new(available: bool) -> Self {
        let mut store = Store::default();
        store.available = available;
        store.shortcut = available;
        Self(Arc::new(Mutex::new(store)))
    }

    pub fn watcher(&self) -> Watcher {
        Watcher {
            store: self.0.clone(),
            generation: 0,
            gesture: Gesture::default(),
        }
    }

    pub fn sync(&self, scope: &str) {
        if let Ok(mut store) = self.0.lock() {
            store.sync(scope, Instant::now());
        }
    }

    // Integration fixture for the post-confirmation parse/voice/pin path.
    // No command, environment variable or release build can enter this path.
    #[cfg(test)]
    pub(crate) fn synthetic_handoff(&self, scope: &str, body: &str) -> bool {
        let Ok(mut store) = self.0.lock() else {
            return false;
        };
        if scope.is_empty() || store.scope != scope || store.available {
            return false;
        }
        let card = item::reduce(body);
        let accepted = card.is_some();
        store.publish(
            Instant::now(),
            if accepted {
                Source::Item
            } else {
                Source::Rejected
            },
            card,
        );
        accepted
    }

    #[cfg(test)]
    pub(crate) fn expire_handoff(&self, scope: &str) {
        let mut store = self.0.lock().unwrap();
        assert!(!store.available);
        store.sync(scope, Instant::now() + std::time::Duration::from_secs(120));
    }

    pub fn signal(&self) -> Option<Signal> {
        self.0.lock().ok()?.signal
    }

    pub fn take_hint(&self, scope: &str) -> Option<String> {
        let mut store = self.0.lock().ok()?;
        if store.scope != scope {
            return None;
        }
        store.hint.take()
    }

    pub fn item_hint(&self, scope: &str) -> Option<String> {
        let mut store = self.0.lock().ok()?;
        if store.scope != scope {
            return None;
        }
        store.item_hint(Instant::now())
    }

    pub fn handoff_help(&self, scope: &str) -> &'static str {
        self.0
            .lock()
            .ok()
            .filter(|s| s.scope == scope)
            .map_or("请打开「截图与装备」查看。", |s| {
                s.handoff_help()
            })
    }

    /// A quick-copy toast is not a review. Only an explicit ReadItem action
    /// that displayed this exact receipt can give meaning to "those three".
    pub fn review_item(&self, scope: &str, show: impl FnOnce(&str) -> bool) -> bool {
        let (id, text) = {
            let Ok(mut store) = self.0.lock() else {
                return false;
            };
            if store.scope != scope {
                return false;
            }
            let Some(review) = store.review(Instant::now()) else {
                return false;
            };
            review
        };
        show(&text)
            && self
                .0
                .lock()
                .is_ok_and(|mut s| s.scope == scope && s.confirm(id, Instant::now()))
    }

    pub fn displayed_attrs(&self, scope: &str, count: u8) -> Option<String> {
        let mut store = self.0.lock().ok()?;
        if store.scope != scope {
            return None;
        }
        store.displayed(count, Instant::now())
    }

    pub fn selected_attrs(&self, scope: &str, count: u8) -> Option<String> {
        let mut store = self.0.lock().ok()?;
        if store.scope != scope {
            return None;
        }
        store.selected(count, Instant::now())
    }

    pub fn clear(&self, scope: &str) {
        if let Ok(mut store) = self.0.lock()
            && store.scope == scope
        {
            store.clear();
        }
    }

    /// Spoken action from the foreground game. Only launch system selection;
    /// even a spoken request can never redeem or read clipboard data.
    pub fn look(&self, scope: &str) -> Result<(), &'static str> {
        self.snip(scope, true)
    }

    fn snip(&self, scope: &str, game_only: bool) -> Result<(), &'static str> {
        let generation = {
            let store = self.0.lock().map_err(|_| UNAVAILABLE)?;
            if scope.is_empty() || store.scope != scope {
                return Err(STALE);
            }
            if !store.available || (game_only && !store.shortcut) {
                return Err(UNAVAILABLE);
            }
            store.generation
        };
        if game_only {
            // SAFETY: borrowed HWND, only used to verify the current game.
            let hwnd = unsafe { GetForegroundWindow() };
            if !foreground(Window {
                hwnd: hwnd as isize,
                pid: pid(hwnd),
            }) {
                return Err(UNAVAILABLE);
            }
        }
        let source = launch();
        let mut store = self.0.lock().map_err(|_| UNAVAILABLE)?;
        if store.generation != generation {
            return Err(STALE);
        }
        store.publish(Instant::now(), source, None);
        if source == Source::Snip {
            Ok(())
        } else {
            Err(SNIP_FAILED)
        }
    }

    pub fn request(&self, scope: &str, op: Control) -> Status {
        if matches!(op, Control::Look) {
            let result = self.snip(scope, false);
            let mut status = self.request(scope, Control::Status);
            if status.error.is_none() {
                match result {
                    Ok(()) => status.hint = Some(SNIP.into()),
                    Err(e) => status.error = Some(e.into()),
                }
            }
            return status;
        }
        self.0.lock().map_or_else(
            |_| Status {
                error: Some(UNAVAILABLE.into()),
                ..Default::default()
            },
            |mut store| store.request(scope, op, Instant::now()),
        )
    }
}

pub struct Watcher {
    store: Arc<Mutex<Store>>,
    generation: u64,
    gesture: Gesture,
}

impl Watcher {
    pub fn active(&self) -> bool {
        self.store
            .lock()
            .is_ok_and(|s| s.available && s.shortcut && !s.scope.is_empty())
    }

    pub fn blur(&mut self) {
        self.gesture = Gesture::default();
    }

    /// Called from price_key only on its verified game path.
    pub fn poll(&mut self, hwnd: HWND, pid: u32, price_busy: bool) {
        let quick = {
            let Ok(s) = self.store.lock() else { return };
            if !s.available || !s.shortcut || s.scope.is_empty() {
                return;
            }
            if self.generation != s.generation {
                self.generation = s.generation;
                self.gesture = Gesture::default();
            }
            s.quick
        };
        let game = Window {
            hwnd: hwnd as isize,
            pid,
        };
        let keys = Keys {
            ctrl: pressed(VK_CONTROL),
            alt: pressed(VK_MENU),
            c: quick && pressed(VK_C),
            q: pressed(VK_Q),
            extra: pressed(VK_SHIFT) || pressed(VK_LWIN) || pressed(VK_RWIN),
        };
        if quick
            && !price_busy
            && self.gesture.copying(keys)
            && let Ok(mut s) = self.store.lock()
            && s.generation == self.generation
        {
            s.copied();
        }
        let Some(action) =
            self.gesture
                .edge(game, keys, quick, price_busy, Instant::now(), &Native)
        else {
            return;
        };
        if !foreground(game)
            || !self
                .store
                .lock()
                .is_ok_and(|s| s.generation == self.generation)
        {
            self.blur();
            return;
        }
        let (source, item) = match action {
            Action::Snip => (launch(), None),
            Action::Handoff(sequence) => {
                let item = deliver(game, sequence, &Native)
                    .filter(|_| foreground(game))
                    .as_deref()
                    .and_then(item::reduce);
                (
                    if item.is_some() {
                        Source::Item
                    } else {
                        Source::Rejected
                    },
                    item,
                )
            }
        };
        if let Ok(mut s) = self.store.lock()
            && s.generation == self.generation
        {
            s.publish(Instant::now(), source, item);
        }
    }
}

struct Native;
impl Clipboard for Native {
    fn sequence(&self) -> u32 {
        // SAFETY: metadata only, sampled at gesture edges.
        unsafe { GetClipboardSequenceNumber() }
    }
    fn owner(&self) -> u32 {
        // SAFETY: borrowed handle; a missing owner yields pid zero.
        pid(unsafe { GetClipboardOwner() })
    }
    fn read(&self, game: Window, sequence: u32) -> Option<String> {
        read_once(game.hwnd as HWND, game.pid, sequence)
    }
}

fn foreground(game: Window) -> bool {
    let hwnd = game.hwnd as HWND;
    // SAFETY: compare top-level borrowed handles and process names only.
    unsafe {
        !hwnd.is_null()
            && game.pid != 0
            && IsIconic(hwnd) == 0
            && IsWindowVisible(hwnd) != 0
            && pid(hwnd) == game.pid
            && crate::overlay::is_game(game.pid)
            && GetForegroundWindow() == hwnd
    }
}

// The OS owns the frame and UI. No callback, redirect, auto-save, URL argument
// or automatic clipboard import. A shell success does not mean a snip succeeded.
const RECTANGLE: &str =
    "ms-screenclip://capture/image?rectangle&enabledModes=RectangleSnip&user-agent=Campfire";

fn launch() -> Source {
    let uri: Vec<u16> = RECTANGLE.encode_utf16().chain([0]).collect();
    // SAFETY: fixed, NUL-terminated URI and verb, no HWND, paths or arguments.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            w!("open"),
            uri.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Source::Snip
    } else {
        Source::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_review_only_then_repeat_exactly_three_without_topping_up_partial_picks() {
        let c = Controller::new(false);
        let scope = "1:2:3:4";
        c.sync(scope);
        let body = "稀有度: 稀有\n测试靴\n铁靴\n--------\n护甲: 145\n移动速度提高 30%\n火焰抗性 +37 (36-40)%\n+90 最大生命";
        let publish = || assert!(c.synthetic_handoff(scope, body));
        publish();
        assert!(c.displayed_attrs(scope, 3).is_none());
        assert!(!c.review_item(scope, |_| false));
        assert!(c.displayed_attrs(scope, 3).is_none());
        let expected = "已收到「测试靴」\n移动速度提高 30%\n最大生命 90\n火焰抗性 37%";
        assert!(c.review_item(scope, |s| s == expected));
        assert_eq!(c.displayed_attrs(scope, 3).as_deref(), Some(expected));
        assert!(c.displayed_attrs("1:2:3:5", 3).is_none());
        assert!(c.displayed_attrs(scope, 2).is_none());
        c.request(
            scope,
            Control::Select {
                leases: vec![1],
                rows: vec!["护甲 145".into()],
            },
        );
        assert!(c.review_item(scope, |_| true));
        assert_eq!(c.selected_attrs(scope, 1).as_deref(), Some("护甲 145"));
        assert!(c.selected_attrs(scope, 3).is_none() && c.displayed_attrs(scope, 3).is_none());
        c.request(
            scope,
            Control::Select {
                leases: vec![],
                rows: vec![],
            },
        );
        assert!(c.displayed_attrs(scope, 3).is_none());
        assert!(!c.review_item(scope, |_| {
            publish();
            true
        }));
        assert!(c.displayed_attrs(scope, 3).is_none());
        assert!(c.review_item(scope, |_| true));
        c.0.lock()
            .unwrap()
            .sync(scope, Instant::now() + std::time::Duration::from_secs(120));
        assert!(c.displayed_attrs(scope, 3).is_none());
    }

    #[test]
    fn isolated_mode_never_starts_a_picker_or_touches_input() {
        let c = Controller::new(false);
        c.sync("1:2:3:4");
        for op in [
            Control::Quick { enabled: true },
            Control::Shortcut { enabled: true },
            Control::Look,
        ] {
            assert!(c.request("1:2:3:4", op).error.is_some());
        }
        assert!(!c.watcher().active());
        assert!(c.look("1:2:3:4").is_err());
        assert!(c.request("1:2:3:5", Control::Look).error.is_some());
        assert!(c.item_hint("1:2:3:4").is_none());
        assert!(c.selected_attrs("1:2:3:4", 1).is_none());
        c.clear("1:2:3:4");
        assert_eq!(
            RECTANGLE,
            "ms-screenclip://capture/image?rectangle&enabledModes=RectangleSnip&user-agent=Campfire"
        );
    }
}
