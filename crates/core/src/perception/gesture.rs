//! The existing price-key watcher supplies the foreground and first refusal.
//! Only Ctrl/C edges can sample sequence metadata. No content is opened until
//! a later, distinct Alt+Q edge consumes this exact copy.
use std::time::{Duration, Instant};

pub(super) const FRESH: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Window {
    pub hwnd: isize,
    pub pid: u32,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub c: bool,
    pub q: bool,
    pub extra: bool,
}

pub(super) trait Clipboard {
    fn sequence(&self) -> u32;
    fn owner(&self) -> u32;
    fn read(&self, window: Window, sequence: u32) -> Option<String>;
}

#[derive(Default)]
pub(super) struct Gesture {
    game: Option<Window>,
    keys: Keys,
    before: Option<u32>,
    copy: Option<Copy>,
}

struct Copy {
    at: Instant,
    before: Option<u32>,
    sequence: Option<u32>,
}

pub(super) enum Action {
    Snip,
    Handoff(Option<u32>),
}

impl Gesture {
    pub fn copying(&self, keys: Keys) -> bool {
        keys.ctrl && keys.c && !self.keys.c && !keys.extra
    }

    pub fn edge(
        &mut self,
        game: Window,
        keys: Keys,
        quick: bool,
        price_busy: bool,
        now: Instant,
        clipboard: &impl Clipboard,
    ) -> Option<Action> {
        let prior = std::mem::replace(&mut self.keys, keys);
        if self.game.replace(game) != Some(game) || price_busy {
            self.before = None;
            self.copy = None;
            return None;
        }
        if self
            .copy
            .as_ref()
            .is_some_and(|c| now.duration_since(c.at) >= FRESH)
        {
            self.copy = None;
        }
        if quick {
            // A same-sample Ctrl+C has no trustworthy baseline. Fail closed
            // instead of mistaking an old item for a new one.
            if keys.ctrl && !prior.ctrl && !keys.c {
                self.before = Some(clipboard.sequence());
            }
            if keys.c && !prior.c {
                self.copy = None;
                if keys.ctrl && !keys.extra {
                    self.copy = Some(Copy {
                        at: now,
                        before: self.before.take(),
                        sequence: None,
                    });
                }
            }
            // Seal on release, never poll while waiting. An unavailable or
            // slow clipboard leaves a rejected attempt, not a screenshot.
            if prior.c && !keys.c {
                if let Some(copy) = &mut self.copy {
                    let sequence = clipboard.sequence();
                    if sequence != 0
                        && copy.before.is_some_and(|old| old != 0 && old != sequence)
                        && clipboard.owner() == game.pid
                    {
                        copy.sequence = Some(sequence);
                    }
                    self.before = Some(sequence);
                }
            }
            if !keys.ctrl {
                self.before = None;
            }
        } else {
            self.copy = None;
            self.before = None;
        }
        if !keys.q || prior.q || !keys.alt || keys.ctrl || keys.c || keys.extra {
            return None;
        }
        Some(match self.copy.take() {
            None => Action::Snip,
            Some(copy) => Action::Handoff(copy.sequence),
        })
    }
}

pub(super) fn deliver(
    game: Window,
    sequence: Option<u32>,
    clipboard: &impl Clipboard,
) -> Option<String> {
    let sequence = sequence?;
    if sequence == 0
        || game.pid == 0
        || game.hwnd == 0
        || clipboard.sequence() != sequence
        || clipboard.owner() != game.pid
    {
        return None;
    }
    let body = clipboard.read(game, sequence)?;
    (clipboard.sequence() == sequence && clipboard.owner() == game.pid).then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const GAME: Window = Window { hwnd: 2, pid: 8 };

    #[derive(Default)]
    struct Fake {
        sequence: Cell<u32>,
        owner: Cell<u32>,
        probes: Cell<u32>,
        reads: Cell<u32>,
        race: bool,
    }
    impl Clipboard for Fake {
        fn sequence(&self) -> u32 {
            self.probes.set(self.probes.get() + 1);
            self.sequence.get()
        }
        fn owner(&self) -> u32 {
            self.owner.get()
        }
        fn read(&self, _: Window, _: u32) -> Option<String> {
            self.reads.set(self.reads.get() + 1);
            if self.race {
                self.sequence.set(99);
            }
            Some("one synthetic item".into())
        }
    }
    fn alt_q() -> Keys {
        Keys {
            alt: true,
            q: true,
            ..Keys::default()
        }
    }
    fn copy(clip: &Fake, alt: bool, busy: bool, quick: bool, t: Instant) -> Gesture {
        let mut g = Gesture::default();
        let ctrl = Keys {
            ctrl: true,
            alt,
            ..Keys::default()
        };
        clip.sequence.set(13);
        clip.owner.set(GAME.pid);
        for keys in [Keys::default(), ctrl, Keys { c: true, ..ctrl }] {
            assert!(g.edge(GAME, keys, quick, busy, t, clip).is_none());
        }
        clip.sequence.set(14);
        for _ in 0..20 {
            assert!(
                g.edge(GAME, Keys::default(), quick, busy, t, clip)
                    .is_none()
            );
        }
        assert_eq!(clip.reads.get(), 0);
        assert_eq!(clip.probes.get(), if quick && !busy { 2 } else { 0 });
        g
    }

    #[test]
    fn distinct_copy_and_confirm_edges_consume_once_without_polling() {
        for alt in [false, true] {
            let clip = Fake::default();
            let t = Instant::now();
            let mut g = copy(&clip, alt, false, true, t);
            let Some(Action::Handoff(seq)) = g.edge(GAME, alt_q(), true, false, t, &clip) else {
                panic!("no handoff")
            };
            assert_eq!(seq, Some(14));
            assert!(deliver(GAME, seq, &clip).is_some());
            assert!(g.edge(GAME, alt_q(), true, false, t, &clip).is_none());
            g.edge(GAME, Keys::default(), true, false, t, &clip);
            assert!(matches!(
                g.edge(GAME, alt_q(), true, false, t, &clip),
                Some(Action::Snip)
            ));
            assert_eq!(clip.reads.get(), 1);
        }
    }

    #[test]
    fn ctrl_d_disabled_stale_or_focus_change_can_never_donate_an_item() {
        let t = Instant::now();
        for (price, enabled, now) in [(true, true, t), (false, false, t), (false, true, t + FRESH)]
        {
            let clip = Fake::default();
            let mut g = copy(&clip, true, price, enabled, t);
            assert!(matches!(
                g.edge(GAME, alt_q(), enabled, false, now, &clip),
                Some(Action::Snip)
            ));
        }
        let clip = Fake::default();
        let mut g = copy(&clip, false, false, true, t);
        assert!(
            g.edge(Window { hwnd: 3, ..GAME }, alt_q(), true, false, t, &clip)
                .is_none()
        );
        assert!(g.edge(GAME, alt_q(), true, false, t, &clip).is_none());
        assert_eq!(clip.reads.get(), 0);
    }

    #[test]
    fn missing_baseline_or_unchanged_copy_rejects_without_falling_back_to_snip() {
        let t = Instant::now();
        for baseline in [false, true] {
            let clip = Fake::default();
            clip.sequence.set(34);
            clip.owner.set(GAME.pid);
            let mut g = Gesture::default();
            g.edge(GAME, Keys::default(), true, false, t, &clip);
            if baseline {
                g.edge(
                    GAME,
                    Keys {
                        ctrl: true,
                        ..Keys::default()
                    },
                    true,
                    false,
                    t,
                    &clip,
                );
            }
            g.edge(
                GAME,
                Keys {
                    ctrl: true,
                    c: true,
                    ..Keys::default()
                },
                true,
                false,
                t,
                &clip,
            );
            g.edge(GAME, Keys::default(), true, false, t, &clip);
            assert!(matches!(
                g.edge(GAME, alt_q(), true, false, t, &clip),
                Some(Action::Handoff(None))
            ));
            assert_eq!(clip.reads.get(), 0);
        }
    }

    #[test]
    fn replaced_or_foreign_never_read_racing_copy_is_discarded() {
        let clip = Fake {
            race: true,
            ..Fake::default()
        };
        clip.sequence.set(42);
        clip.owner.set(1);
        assert!(deliver(GAME, Some(42), &clip).is_none());
        clip.owner.set(GAME.pid);
        assert!(deliver(GAME, Some(41), &clip).is_none());
        assert!(deliver(GAME, None, &clip).is_none());
        assert_eq!(clip.reads.get(), 0);
        assert!(deliver(GAME, Some(42), &clip).is_none());
        assert_eq!(clip.reads.get(), 1);
    }
}
