use super::item;
use campfire_protocol::perception::{
    Control, EXPIRED, Equipment, Receipt, SNIP, SNIP_FAILED, STALE, Signal, Source, Status,
    UNAVAILABLE,
};
use std::time::{Duration, Instant};

const LIFETIME: Duration = Duration::from_secs(120);
const FAILED: &str = "没有确认这次装备。请重新复制后按 Alt+Q，或到篝火直接粘贴。";

struct Lease {
    id: u32,
    until: Instant,
}

struct Last {
    id: u32,
    summary: String,
    rows: Vec<String>,
    reviewed: bool,
}

impl Last {
    fn hint(&self) -> String {
        std::iter::once(&self.summary)
            .chain(&self.rows)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Default)]
pub(super) struct Store {
    pub scope: String,
    pub generation: u64,
    pub available: bool,
    pub shortcut: bool,
    pub quick: bool,
    pub signal: Option<Signal>,
    pub hint: Option<String>,
    next: u32,
    pending: Vec<(u32, Equipment)>,
    last: Option<Last>,
    timed_out: bool,
    leases: Vec<Lease>,
    selected: Option<(Vec<u32>, Vec<String>)>,
}

impl Store {
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.signal = None;
        self.pending.clear();
        self.last = None;
        self.timed_out = false;
        self.hint = None;
        self.leases.clear();
        self.selected = None;
    }

    pub fn sync(&mut self, scope: &str, now: Instant) {
        if self.scope != scope {
            self.clear();
            self.scope = scope.to_owned();
            self.quick = false;
        }
        self.expire(now);
    }

    fn expire(&mut self, now: Instant) {
        if let Some(last) = &self.last {
            self.timed_out = self
                .leases
                .iter()
                .any(|s| s.id == last.id && s.until <= now);
        }
        self.leases.retain(|s| s.until > now);
        let valid = |id| self.leases.iter().any(|s| s.id == id);
        self.pending.retain(|(id, _)| valid(*id));
        if self.signal.is_some_and(|s| !valid(s.id)) {
            self.signal = None;
            self.pending.clear();
            self.hint = None;
        }
        if self.last.as_ref().is_some_and(|last| !valid(last.id)) {
            self.last = None;
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|(ids, _)| ids.iter().any(|id| !valid(*id)))
        {
            self.selected = None;
        }
    }

    fn lease(&mut self, now: Instant) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        // Only the latest card, workbench's four visible cards and transient
        // actions may be live. Expiration is absolute, never extended on read.
        if self.leases.len() == 8 {
            self.leases.remove(0);
        }
        self.leases.push(Lease {
            id: self.next,
            until: now + LIFETIME,
        });
        self.expire(now);
        self.next
    }

    pub fn copied(&mut self) {
        // Until the player confirms, "the thing I just copied" is unknown.
        // Existing cards remain available only as explicit older choices.
        self.last = None;
        self.timed_out = false;
        self.hint = None;
    }

    fn forget(&mut self) {
        self.copied();
        self.selected = None;
        let event = self.signal.take();
        self.leases.retain(|s| {
            !event.is_some_and(|sig| sig.id == s.id)
                && !self.pending.iter().any(|(id, _)| *id == s.id)
        });
        self.pending.clear();
    }

    pub fn publish(&mut self, now: Instant, source: Source, card: Option<Equipment>) {
        if source != Source::Item || self.signal.is_some_and(|s| s.source != Source::Item) {
            self.forget();
        }
        let id = self.lease(now);
        self.timed_out = false;
        self.last = card.as_ref().map(|card| Last {
            id,
            summary: item::heading(card),
            rows: item::defaults(card),
            reviewed: false,
        });
        let hint = match source {
            Source::Snip => SNIP.to_owned(),
            Source::Unavailable => SNIP_FAILED.to_owned(),
            Source::Rejected => FAILED.to_owned(),
            Source::Item => self
                .last
                .as_ref()
                .map_or_else(|| FAILED.to_owned(), Last::hint),
        };
        self.selected = None;
        if let Some(card) = card {
            if self.pending.len() == 3 {
                let old = self.pending.remove(0).0;
                self.leases.retain(|s| s.id != old);
            }
            self.pending.push((id, card));
        }
        self.hint = Some(hint);
        self.signal = Some(Signal { id, source });
    }

    pub fn item_hint(&mut self, now: Instant) -> Option<String> {
        self.expire(now);
        self.last.as_ref().map(Last::hint)
    }

    // This state never retains an expired receipt, item name or attributes.
    pub fn handoff_help(&self) -> &'static str {
        match (self.timed_out, self.shortcut, self.quick) {
            (true, _, true) => "上件装备已过期。请重新 Ctrl+C 复制，8 秒内按 Alt+Q。",
            (true, _, false) => "上件装备已过期。请在「截图与装备」重新粘贴，或开启本局快速交付。",
            (_, false, _) => "请在「截图与装备」粘贴，或打开 Alt+Q 和本局快速交付。",
            (_, true, false) => "请在「截图与装备」开启本局快速交付，Ctrl+C 复制后按 Alt+Q。",
            (_, true, true) => "还没有交付装备。请指向装备按 Ctrl+C，8 秒内按 Alt+Q。",
        }
    }

    pub fn review(&mut self, now: Instant) -> Option<(u32, String)> {
        self.expire(now);
        let last = self.last.as_mut()?;
        last.reviewed = false;
        Some((last.id, last.hint()))
    }

    pub fn confirm(&mut self, id: u32, now: Instant) -> bool {
        self.expire(now);
        if let Some(last) = self.last.as_mut()
            && last.id == id
        {
            last.reviewed = self.selected.is_none();
            return true;
        }
        false
    }

    pub fn displayed(&mut self, count: u8, now: Instant) -> Option<String> {
        self.expire(now);
        let last = self.last.as_ref()?;
        (self.selected.is_none() && last.reviewed && count == 3 && last.rows.len() == 3)
            .then(|| last.hint())
    }

    pub fn selected(&mut self, count: u8, now: Instant) -> Option<String> {
        self.expire(now);
        let (_, rows) = self.selected.as_ref()?;
        (count > 0 && rows.len() == usize::from(count)).then(|| rows.join("\n"))
    }

    pub fn request(&mut self, scope: &str, op: Control, now: Instant) -> Status {
        let mut reply = Status::default();
        if scope.is_empty() || self.scope != scope {
            reply.error = Some(STALE.into());
            return reply;
        }
        self.expire(now);
        match op {
            Control::Status => {}
            Control::Look => reply.error = Some(UNAVAILABLE.into()), // handled by the controller
            Control::Shortcut { enabled } => {
                self.clear();
                self.shortcut = enabled && self.available;
                self.quick = false;
                if enabled && !self.available {
                    reply.error = Some(UNAVAILABLE.into());
                }
            }
            Control::Quick { enabled } => {
                if !enabled {
                    self.clear();
                }
                self.quick = enabled && self.available && self.shortcut;
                self.generation = self.generation.wrapping_add(1);
                if enabled && !self.quick {
                    reply.error = Some(UNAVAILABLE.into());
                }
            }
            Control::ReadItem => {
                reply.hint = self.item_hint(now);
                if reply.hint.is_none() {
                    reply.error = Some(EXPIRED.into());
                }
            }
            Control::Claim { id } => {
                if self
                    .signal
                    .is_some_and(|s| s.id == id && s.source == Source::Item)
                {
                    for (id, item) in self.pending.drain(..) {
                        if let Some(lease) = self.leases.iter().find(|s| s.id == id) {
                            reply.receipts.push(Receipt {
                                id,
                                defaults: item::defaults(&item),
                                item,
                                remaining_ms: lease.until.saturating_duration_since(now).as_millis()
                                    as u64,
                            });
                        }
                    }
                    self.signal = None;
                } else {
                    reply.error = Some(EXPIRED.into());
                }
            }
            Control::Discard { id } => {
                self.leases.retain(|s| s.id != id);
                self.expire(now);
            }
            Control::Manual { summary, rows } => {
                // Only a locally parsed summary is accepted, not arbitrary
                // clipboard text. Keep the full manual card in React alone.
                if item::safe(&summary, 22)
                    && summary.starts_with("已收到「")
                    && rows.len() <= 3
                    && rows
                        .iter()
                        .all(|r| item::safe(r, 18) && r.bytes().any(|b| b.is_ascii_digit()))
                {
                    self.forget();
                    let id = self.lease(now);
                    self.last = Some(Last {
                        id,
                        summary,
                        rows,
                        reviewed: false,
                    });
                    reply.lease = Some(id);
                } else {
                    reply.error = Some(FAILED.into());
                }
            }
            Control::Select { leases, rows } => {
                if let Some(last) = &mut self.last {
                    last.reviewed = false;
                }
                self.selected = None;
                if !rows.is_empty() {
                    if (1..=2).contains(&leases.len())
                        && rows.len() <= 3
                        && leases
                            .iter()
                            .all(|id| self.leases.iter().any(|s| s.id == *id))
                        && rows.iter().all(|r| item::safe(r, 72))
                    {
                        self.selected = Some((leases, rows));
                    } else {
                        reply.error = Some("属性已过期，请重新选择。".into());
                    }
                }
            }
            Control::Forget => self.forget(),
            Control::Clear => self.clear(),
        }
        if let Some(id) = reply.lease
            && let Some(lease) = self.leases.iter().find(|s| s.id == id)
        {
            reply.remaining_ms = lease.until.saturating_duration_since(now).as_millis() as u64;
        }
        reply.signal = self.signal;
        reply.available = self.available;
        reply.shortcut = self.shortcut;
        reply.quick = self.quick;
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCOPE: &str = "1:2:3:4";
    fn ready(t: Instant) -> Store {
        let mut s = Store {
            available: true,
            shortcut: true,
            ..Default::default()
        };
        s.sync(SCOPE, t);
        s.request(SCOPE, Control::Quick { enabled: true }, t);
        let card = item::reduce("稀有度: 稀有\n示例甲\n合成背心\n--------\n护甲: 400").unwrap();
        s.publish(t, Source::Item, Some(card));
        s
    }

    #[test]
    fn help_distinguishes_expiry_missing_handoff_and_opt_in_without_keeping_an_item() {
        let t = Instant::now();
        let mut s = ready(t);
        s.sync(SCOPE, t + LIFETIME);
        assert!(s.last.is_none() && s.pending.is_empty());
        assert!(s.handoff_help().contains("已过期"));
        s.copied();
        assert!(s.handoff_help().contains("8 秒内按 Alt+Q"));
        s.sync("1:2:3:5", t + LIFETIME);
        assert!(s.handoff_help().contains("开启本局快速交付"));
        s.request(
            "1:2:3:5",
            Control::Shortcut { enabled: false },
            t + LIFETIME,
        );
        assert!(s.handoff_help().contains("打开 Alt+Q"));
        assert!(!s.handoff_help().contains("已过期"));
    }

    #[test]
    fn no_data_in_signal_single_claim_and_no_expiry_refresh() {
        let t = Instant::now();
        let mut s = ready(t);
        let id = s.signal.unwrap().id;
        assert_eq!(
            serde_json::to_string(&s.signal).unwrap(),
            r#"{"id":1,"source":"item"}"#
        );
        let late = t + Duration::from_secs(119);
        let reply = s.request(SCOPE, Control::Claim { id }, late);
        assert_eq!(reply.receipts.len(), 1);
        assert_eq!(reply.receipts[0].remaining_ms, 1000);
        assert!(
            s.request(SCOPE, Control::Claim { id }, late)
                .receipts
                .is_empty()
        );
        assert!(s.item_hint(late).unwrap().contains("示例甲"));
        assert!(s.item_hint(t + LIFETIME).is_none());
    }

    #[test]
    fn earliest_source_expiry_clears_exact_selection() {
        let t = Instant::now();
        let mut s = ready(t);
        let a = s.signal.unwrap().id;
        s.request(SCOPE, Control::Claim { id: a }, t);
        let later = t + Duration::from_secs(119);
        let b = s
            .request(
                SCOPE,
                Control::Manual {
                    summary: "已收到「示例乙」".into(),
                    rows: vec![],
                },
                later,
            )
            .lease
            .unwrap();
        let op = Control::Select {
            leases: vec![a, b],
            rows: vec!["生命 +25".into(), "护甲 +60".into(), "火焰抗性 +5%".into()],
        };
        assert!(s.request(SCOPE, op, later).error.is_none());
        assert_eq!(s.selected(2, later), None);
        assert_eq!(s.selected(3, later).unwrap().lines().count(), 3);
        assert_eq!(s.selected(3, t + LIFETIME), None);
        assert!(s.item_hint(t + LIFETIME).unwrap().contains("示例乙"));
    }

    #[test]
    fn only_this_scope_and_grant_can_hold_a_fast_handoff() {
        let t = Instant::now();
        let mut s = ready(t);
        assert!(
            s.request("1:2:3:5", Control::Claim { id: 1 }, t)
                .receipts
                .is_empty()
        );
        s.sync("1:2:3:5", t);
        assert!(!s.quick && s.signal.is_none() && s.item_hint(t).is_none());
        let mut s = ready(t);
        s.request(SCOPE, Control::Quick { enabled: false }, t);
        assert!(!s.quick && s.item_hint(t).is_none());
        let mut s = ready(t);
        s.publish(t, Source::Rejected, None);
        assert!(s.item_hint(t).is_none());
        assert!(
            s.request(SCOPE, Control::Claim { id: 1 }, t)
                .receipts
                .is_empty()
        );
    }

    #[test]
    fn closed_workbench_keeps_three_individually_timed_handoffs() {
        let t = Instant::now();
        let mut s = ready(t);
        for i in 1..4 {
            s.copied();
            assert!(s.item_hint(t).is_none());
            let card = item::reduce("稀有度: 稀有\n测试物品\n铁靴\n--------\n护甲: 123").unwrap();
            s.publish(t + Duration::from_secs(i), Source::Item, Some(card));
        }
        let now = t + Duration::from_secs(4);
        let old = s.request(SCOPE, Control::Claim { id: 1 }, now);
        assert!(old.receipts.is_empty());
        let reply = s.request(SCOPE, Control::Claim { id: 4 }, now);
        let cards: Vec<_> = reply
            .receipts
            .iter()
            .map(|s| (s.id, s.remaining_ms))
            .collect();
        assert_eq!(cards, [(2, 117000), (3, 118000), (4, 119000)]);
        s.request(SCOPE, Control::Forget, now);
        assert!(s.item_hint(now).is_none());
    }
}
