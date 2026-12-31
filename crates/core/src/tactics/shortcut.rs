//! Passive game-only chord. Never registers a global key, reads text,
//! sends input, or replaces an existing modal.
use crate::price_key::{pid, pressed};
use std::{
    process::Child,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_T,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

#[derive(Default)]
pub struct Shortcut {
    child: Option<Child>,
    held: bool,
    client: Option<(usize, u32)>,
    ticket: u32,
    pending: Option<(String, u64, Instant)>,
}

impl Shortcut {
    fn foreground() -> Option<(usize, u32)> {
        // SAFETY: the borrowed handle is only compared, never retained for input.
        let window = unsafe { GetForegroundWindow() };
        let owner = pid(window);
        (owner != 0).then_some((window as usize, owner))
    }

    pub fn same_client(&self) -> bool {
        self.client.is_some() && self.client == Self::foreground()
    }

    fn edge(&mut self, key: bool, ctrl: bool, shift: bool, other: bool) -> bool {
        let rising = key && !self.held;
        self.held = key;
        rising && ctrl && shift && !other
    }

    pub fn hit(&mut self, in_game: bool) -> bool {
        let client = in_game.then(Self::foreground).flatten();
        if client.is_none() || self.client != client {
            // Don't sample another application's keys. Require a release
            // after alt-tabbing back, even if T was held elsewhere.
            self.held = true;
            self.client = client;
            return false;
        }
        self.edge(
            pressed(VK_T),
            pressed(VK_CONTROL),
            pressed(VK_SHIFT),
            pressed(VK_MENU) || pressed(VK_LWIN) || pressed(VK_RWIN),
        )
    }

    pub fn open(&mut self, scope: &str, epoch: u64) {
        if crate::tray::open(&mut self.child).is_ok() {
            self.ticket = self.ticket.wrapping_add(1).max(1);
            self.pending = Some((scope.into(), epoch, Instant::now() + Duration::from_secs(8)));
        }
    }

    pub fn next(&mut self, scope: &str, epoch: u64) -> Option<u32> {
        let (owner, map, end) = self.pending.take()?;
        (owner == scope && map == epoch && Instant::now() < end).then_some(self.ticket)
    }
}

#[cfg(test)]
#[test]
fn only_a_fresh_control_shift_t_in_scope() {
    let mut s = Shortcut::default();
    assert!(!s.hit(false));
    assert!(!s.edge(true, true, true, false)); // a key held outside the game
    assert!(!s.edge(false, false, false, true)); // Alt+Q
    assert!(!s.edge(false, true, false, false)); // Ctrl+D
    assert!(!s.edge(true, true, true, true)); // Alt/Win modifier
    assert!(!s.edge(true, true, true, false)); // held
    assert!(!s.edge(false, true, true, false));
    assert!(s.edge(true, true, true, false));
    s.pending = Some(("a".into(), 1, Instant::now() + Duration::from_secs(1)));
    assert_eq!(s.next("a", 2), None);
    assert_eq!(s.next("a", 1), None);
    s.pending = Some(("a".into(), 1, Instant::now() + Duration::from_secs(1)));
    assert_eq!(s.next("b", 1), None);
}
