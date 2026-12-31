//! Passive, foreground-only shortcut. No Windows shortcut reservation, input
//! hooks, key injection, or clipboard listener. A new query discards the last.
use campfire_protocol::pricing::{PriceUpdate, Shortcut};
use std::{
    io::{self, Write},
    process::{Child, Command, Stdio},
    ptr, thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::{
        DataExchange::{
            CloseClipboard, GetClipboardData, GetClipboardOwner, GetClipboardSequenceNumber,
            OpenClipboard,
        },
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    },
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_CONTROL, VK_D, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsIconic},
    },
};

const WAIT: Duration = Duration::from_secs(8);
const UNICODE_TEXT: u32 = 13;

pub(crate) fn pid(hwnd: HWND) -> u32 {
    let mut id = 0;
    if !hwnd.is_null() {
        // SAFETY: borrowed HWND, valid out parameter. A disappeared window returns zero.
        unsafe { GetWindowThreadProcessId(hwnd, &mut id) };
    }
    id
}

#[derive(Clone, Copy)]
struct Ticket {
    start: Instant,
    sequence: u32,
    game: u32,
}

impl Ticket {
    fn check(
        self,
        game: u32,
        sequence: u32,
        owner: u32,
        read: impl FnOnce() -> Option<String>,
    ) -> Option<PriceUpdate> {
        if self.game != game || game == 0 {
            return Some(PriceUpdate::Manual);
        }
        if self.start.elapsed() >= WAIT {
            return Some(PriceUpdate::Expired);
        }
        if self.sequence == 0 || sequence == 0 {
            return Some(PriceUpdate::Retry);
        }
        if self.sequence == sequence {
            return None;
        }
        if owner == game
            && let Some(body) = read()
            && looks_like_item(&body)
        {
            return Some(PriceUpdate::Item(body));
        }
        Some(PriceUpdate::Retry)
    }
}

// Reject non-item text at the native boundary, before passing it to the WebView.
// The second-stage parser still validates the entire item and each numeric field.
pub(crate) fn looks_like_item(text: &str) -> bool {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let header = |s: &str| {
        s.split_once([':', '：'])
            .filter(|(_, value)| !value.trim().is_empty())
            .map(|(k, _)| k.split_whitespace().collect::<String>())
    };
    let first = lines.next().and_then(header);
    let rarity = match first.as_deref() {
        Some("物品类别" | "物品种类" | "物品类型" | "物品分类") => {
            lines.next().and_then(header)
        }
        _ => first,
    };
    text.len() <= 32768
        && matches!(rarity.as_deref(), Some("稀有度" | "稀有度等級" | "Rarity"))
        && lines.next().is_some_and(|s| !s.trim().is_empty())
        && lines.any(|s| {
            let s = s.trim();
            s.len() >= 4 && s.bytes().all(|c| c == b'-')
        })
}

pub(crate) fn read_once(game: HWND, process: u32, sequence: u32) -> Option<String> {
    // SAFETY: read CF_UNICODETEXT only from this game's new clipboard allocation.
    // Bound by GlobalSize & a cap, require a terminator, unlock and close on every path.
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return None;
        }
        let body = (|| {
            if GetForegroundWindow() != game
                || pid(game) != process
                || GetClipboardSequenceNumber() != sequence
                || pid(GetClipboardOwner()) != process
            {
                return None;
            }
            let handle = GetClipboardData(UNICODE_TEXT);
            if handle.is_null() {
                return None;
            }
            let size = GlobalSize(handle);
            if !(4..=65536).contains(&size) {
                return None;
            }
            let data = GlobalLock(handle).cast::<u16>();
            if data.is_null() {
                return None;
            }
            let slice = std::slice::from_raw_parts(data, size / 2);
            let text = slice
                .iter()
                .position(|&u| u == 0)
                .and_then(|len| String::from_utf16(&slice[..len]).ok());
            GlobalUnlock(handle);
            text
        })();
        CloseClipboard();
        body
    }
}

fn send(child: &mut Option<Child>, update: PriceUpdate) -> io::Result<()> {
    if child.is_none() && update == PriceUpdate::Waiting {
        let exe = std::env::current_exe()?.with_file_name("campfire.exe");
        *child = Some(
            Command::new(exe)
                .arg("--price")
                .stdin(Stdio::piped())
                .spawn()?,
        );
    }
    let Some(pipe) = child.as_mut().and_then(|c| c.stdin.as_mut()) else {
        return Err(io::ErrorKind::BrokenPipe.into());
    };
    let mut message = serde_json::to_vec(&update)?;
    message.push(b'\n');
    pipe.write_all(&message)
}

pub(crate) fn pressed(key: u16) -> bool {
    // SAFETY: only the current high bit, never the system-wide transition history.
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

fn trigger(
    mode: Shortcut,
    was_down: bool,
    down: bool,
    ctrl: bool,
    shift: bool,
    other: bool,
) -> bool {
    mode != Shortcut::Off
        && !was_down
        && down
        && ctrl
        && !other
        && shift == (mode == Shortcut::Shift)
}

pub fn start(perception: crate::perception::Watcher) {
    let _ = thread::Builder::new()
        .name("campfire-price".into())
        .spawn(move || watch(perception));
}

fn watch(mut perception: crate::perception::Watcher) {
    let mut last = (ptr::null_mut(), 0);
    let mut game = false;
    let mut key = Shortcut::Off;
    let mut down = false;
    let mut popup: Option<Child> = None;
    let mut source = (ptr::null_mut(), 0);
    let mut hidden = false;
    let mut pending: Option<Ticket> = None;
    loop {
        thread::sleep(Duration::from_millis(
            if game && (key != Shortcut::Off || perception.active()) {
                14
            } else {
                85
            },
        ));
        // SAFETY: all HWNDs are only borrowed for the foreground check.
        let hwnd = unsafe { GetForegroundWindow() };
        let id = pid(hwnd);
        if popup
            .as_mut()
            .is_some_and(|c| !matches!(c.try_wait(), Ok(None)))
        {
            popup = None;
            pending = None;
        }
        if (hwnd, id) != last {
            let price_focus = popup.as_ref().is_some_and(|p| p.id() == id);
            last = (hwnd, id);
            game = id != 0 && !price_focus && crate::overlay::is_game(id);
            if popup.is_some() {
                if game && source != last {
                    // A different game client must never inherit another's item.
                    popup = None;
                    pending = None;
                } else {
                    if !game && pending.take().is_some() {
                        let _ = send(&mut popup, PriceUpdate::Manual);
                    }
                    let hide = !game && !price_focus;
                    if hidden != hide {
                        hidden = hide;
                        let _ = send(
                            &mut popup,
                            if hide {
                                PriceUpdate::Hide
                            } else {
                                PriceUpdate::Resume
                            },
                        );
                    }
                }
            }
            if game {
                key = Shortcut::load();
                down = key != Shortcut::Off && pressed(VK_D);
            }
        }
        if popup.is_some() && pid(source.0) != source.1 {
            popup = None;
            pending = None;
        }
        if !game {
            perception.blur();
            continue;
        }
        if unsafe { IsIconic(hwnd) } != 0 {
            perception.blur();
            pending = None;
            popup = None;
            continue;
        }
        if key == Shortcut::Off {
            perception.poll(hwnd, id, false);
            continue;
        }
        let now = pressed(VK_D);
        let fire = now
            && trigger(
                key,
                down,
                now,
                pressed(VK_CONTROL),
                pressed(VK_SHIFT),
                pressed(VK_MENU) || pressed(VK_LWIN) || pressed(VK_RWIN),
            );
        down = now;
        // The price window owns the entire Ctrl+D copy gesture, including
        // the tick on which it consumes the clipboard or times out.
        perception.poll(hwnd, id, fire || pending.is_some());
        if fire && unsafe { GetForegroundWindow() } == hwnd && crate::overlay::is_game(id) {
            // Capture metadata BEFORE starting the WebView. No content read here.
            source = last;
            hidden = false;
            pending = Some(Ticket {
                start: Instant::now(),
                game: id,
                sequence: unsafe { GetClipboardSequenceNumber() },
            });
            if send(&mut popup, PriceUpdate::Waiting).is_err() {
                popup = None;
                pending = None;
            }
        }
        if let Some(ticket) = pending {
            let sequence = unsafe { GetClipboardSequenceNumber() };
            let owner = if sequence != ticket.sequence {
                pid(unsafe { GetClipboardOwner() })
            } else {
                0
            };
            if let Some(message) =
                ticket.check(id, sequence, owner, || read_once(hwnd, id, sequence))
            {
                pending = None;
                if send(&mut popup, message).is_err() {
                    popup = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_edge_and_exact_modifiers_only() {
        for (key, shift) in [(Shortcut::Normal, false), (Shortcut::Shift, true)] {
            assert!(trigger(key, false, true, true, shift, false));
            assert!(!trigger(key, true, true, true, shift, false));
            assert!(!trigger(key, false, true, true, !shift, false));
            assert!(!trigger(key, false, true, false, shift, false));
            assert!(!trigger(key, false, true, true, shift, true));
        }
        assert!(!trigger(Shortcut::Off, false, true, true, false, false));
    }
    #[test]
    fn stale_foreign_empty_and_expired_skip_content_access() {
        let ticket = Ticket {
            start: Instant::now(),
            sequence: 44,
            game: 321,
        };
        let denied = || panic!("unexpected read");
        assert_eq!(ticket.check(321, 44, 321, denied), None);
        assert_eq!(ticket.check(321, 45, 0, denied), Some(PriceUpdate::Retry));
        assert_eq!(ticket.check(321, 45, 987, denied), Some(PriceUpdate::Retry));
        assert_eq!(ticket.check(321, 0, 321, denied), Some(PriceUpdate::Retry));
        assert_eq!(
            ticket.check(987, 45, 321, denied),
            Some(PriceUpdate::Manual)
        );
        assert_eq!(
            Ticket {
                start: Instant::now() - WAIT,
                ..ticket
            }
            .check(321, 45, 321, denied),
            Some(PriceUpdate::Expired)
        );
        assert_eq!(
            ticket.check(321, 45, 321, || Some("unrelated".to_owned())),
            Some(PriceUpdate::Retry)
        );
        let msg = "物品类别: 护甲\r\n稀有度: 稀有\r\n靴子\r\n--------\r\n物品等级: 50";
        assert_eq!(
            ticket.check(321, 45, 321, || Some(msg.into())),
            Some(PriceUpdate::Item(msg.into()))
        );
        assert!(looks_like_item(
            "稀 有 度: 通货\n神圣石\n--------\n堆叠数量: 1/10"
        ));
        assert!(!looks_like_item("hello\n稀有度: 通货\n神圣石\n--------"));
    }
}
