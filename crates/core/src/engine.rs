use crate::journal::{CoachLine, Recognition};
use crate::model::{
    startup::Preferences,
    usage::{Answer as ModelAnswer, Ledger, Provider},
};
use campfire_protocol::{Action, Entry, Sensing, Snapshot};
use campfire_protocol::{credential::Operation, model::Startup};
mod chats;
#[cfg(windows)]
mod local_tools;
#[cfg(windows)]
pub use local_tools::LocalTools;

/// Normalized evidence from an adapter. Historical signals may update labels but never arm timers.
pub enum Signal {
    Session,
    Travel,
    Uncertain,
    Zone {
        id: String,
        name: String,
        level: u8,
        safe: bool,
        at: String,
    },
    Down {
        name: String,
        pair: bool,
    },
    Peer(String),
    Rank {
        actor: campfire_protocol::Character,
        description: String,
    },
    Fact {
        kind: &'static str,
        text: String,
    },
}

#[derive(Copy, Clone, PartialEq)]
pub enum Topic {
    Reward,
    Death,
    Gear,
}
impl Topic {
    fn key(self) -> &'static str {
        match self {
            Self::Reward => "reward",
            Self::Death => "death",
            Self::Gear => "gear",
        }
    }
}
pub trait Adapter {
    fn atlas(&self) -> &'static crate::journal::Atlas;
    fn name(&self) -> &'static str;
    fn parse(&self, input: &str) -> Option<Action>;
    fn topic(&self, input: &str) -> Option<Topic>;
    fn teach(&self, topic: Topic, level: u8, completed: bool) -> &'static str;
}
#[derive(Copy, Clone, PartialEq)]
enum Place {
    Unknown,
    Field,
    Town(u64),
}
#[derive(Copy, Clone, PartialEq)]
enum Reward {
    Unsure,
    Pending(u64),
    Done,
    Skipped,
}
#[derive(Copy, Clone, PartialEq)]
enum Candidate {
    Note,
    Reward,
    Map,
    Review,
}

// Milliseconds inside the engine. Round only for presentation, never before comparing deadlines.
const SECOND: u64 = 1000;
const SETTLE: u64 = 8 * SECOND;
const WINDOW: u64 = 60 * SECOND;
const DEATH_WINDOW: u64 = 8 * 60 * SECOND;
const SILENCE: u64 = 15 * 60 * SECOND;
const COOLDOWN: u64 = 5 * 60 * SECOND;
const MAX_HISTORY: usize = 60;

/// A one-shot field message. It owns no checklist rows, no progress and no
/// town reminder. Cooldowns use process time and a bounded atlas key.
#[cfg(windows)]
#[derive(Default)]
struct FieldNotices {
    epoch: u64,
    /// Last live town -> uninterrupted loading -> first live zone only.
    tactics_departure: Option<(u64, u64)>,
    pending: Option<(u64, &'static str, &'static str)>,
    shown: std::collections::HashMap<&'static str, u64>,
}

pub struct Engine<A> {
    game: A,
    pub journal: crate::journal::Journal,
    sensing: Sensing,
    // A login-verified position, separate from a live visit. Only the
    // original client and bound profile can use its rows.
    recovery: Option<(u32, u16)>,
    last_field: Option<String>,
    in_field: bool,
    automatic_place: bool,
    location: Place,
    reward: Reward,
    note: String,
    deaths: Vec<u64>,
    spoken: Vec<u64>,
    quiet_until: u64,
    muted: bool,
    #[cfg(windows)]
    notices: FieldNotices,
    reward_sent: bool,
    review_sent: bool,
    town_used: bool,
    history: Vec<Entry>,
    threads: chats::Threads,
    trace: Vec<Entry>,
    topic: Topic,
    level: u8,
    since: u64,
    session: u32,
    last_tick: Option<u64>,
    pub voice: bool,
    pub speech: Option<String>,
    model: String,
    // Never reuse UI history here. It includes private reminders, local commands
    // and replies from other providers.
    ollama_history: Vec<Entry>,
    pub cloud: crate::deepseek::Cloud,
    pub pending: Option<std::sync::mpsc::Receiver<ModelAnswer>>,
    preferences: Preferences,
    pub(crate) ledger: Ledger,
}
fn record(list: &mut Vec<Entry>, at: u64, kind: &str, text: &str) {
    if list.len() == MAX_HISTORY {
        list.remove(0);
    }
    list.push(Entry {
        at: at / SECOND,
        kind: kind.into(),
        text: text.into(),
    });
}
impl<A: Adapter> Engine<A> {
    fn live_field(&self) -> bool {
        self.automatic_place
            && self.location == Place::Field
            && self.in_field
            && self.sensing.status == "watching"
            && !self.sensing.loading
            && !self.sensing.manual
            && !self.sensing.historical
    }
    fn checklist_field(&self) -> bool {
        self.live_field()
            || (self.sensing.restored
                && self
                    .recovery
                    .is_some_and(|(_, slot)| Some(slot) == self.journal.recovery_slot())
                && !self.journal.locked())
    }

    pub fn recovered_client(&self) -> Option<u32> {
        self.recovery.map(|(client, _)| client)
    }

    #[cfg(windows)]
    pub fn tactics_departure(&self) -> Option<u64> {
        self.notices
            .tactics_departure
            .filter(|(_, at)| *at == self.map_epoch())
            .map(|(from, _)| from)
    }

    #[cfg(windows)]
    pub fn tactics_context(
        &self,
        now: u64,
    ) -> (campfire_protocol::tactics::Context, &'static str, bool) {
        use campfire_protocol::tactics::Context;
        let quiet = self.muted || self.quiet_until > now.saturating_sub(self.since);
        if self.sensing.loading {
            return (Context::Loading, "", quiet);
        }
        if self.journal.locked()
            || !self.automatic_place
            || self.sensing.historical
            || self.sensing.manual
            || self.sensing.status != "watching"
        {
            return (Context::Manual, "", quiet);
        }
        if matches!(self.location, Place::Town(_)) {
            return (Context::Town, "", quiet);
        }
        let atlas = self.game.atlas();
        if self.live_field()
            && let Some(id) = self.last_field.as_deref()
            && let Some((name, false)) = atlas.lookup(id, &self.sensing.area)
            && atlas.battlefield(name)
        {
            return (Context::Field, name, quiet);
        }
        (Context::Other, "", quiet)
    }

    pub fn revoke_recovery(&mut self) {
        #[cfg(windows)]
        {
            self.notices.epoch = self.notices.epoch.wrapping_add(1);
        }
        if self.recovery.take().is_some() {
            self.sensing.restored = false;
            self.journal.invalidate_checklist();
        }
    }

    /// Never call observe(Zone, true) for a pre-start map: it would arm
    /// reminders, count a second entry and expose it to the model provider.
    pub fn recover_field(&mut self, client: u32, id: String, area: String, level: u8, at: String) {
        let Some(slot) = self.journal.recovery_slot() else {
            return;
        };
        if self.sensing.status != "watching"
            || self.sensing.manual
            || self.sensing.loading
            || !self.journal.restore_rows(&id, &area)
        {
            return;
        }
        self.recovery = Some((client, slot));
        self.sensing.historical = true;
        self.sensing.restored = !self.journal.locked();
        self.last_field = Some(id);
        self.in_field = true;
        self.sensing.area = area;
        self.sensing.area_level = level;
        self.sensing.area_at = at;
    }

    pub fn checklist(&self, now: u64) -> Option<crate::journal::MapChecklist> {
        if !self.checklist_field() {
            return None;
        }
        let mut map = self.journal.checklist(now)?;
        map.client = self.recovered_client();
        Some(map)
    }

    /// The first foreground check consumes the opportunity to announce a
    /// visit. Alt-tabbing back, reopening the overlay or unlocking an old
    /// visit cannot turn a stale event into a new notice.
    #[cfg(windows)]
    pub fn field_notice(
        &mut self,
        now: u64,
        active: impl FnOnce() -> bool,
    ) -> Option<&'static str> {
        let (entered, area, text) = self.notices.pending?;
        if now.saturating_sub(entered) >= 4 * SECOND
            || !self.live_field()
            || self.muted
            || self.quiet_until > now.saturating_sub(self.since)
            || self.journal.locked()
            || !active()
        {
            self.notices.pending = None;
            return None;
        }
        if self.notices.shown.get(area) != Some(&entered) {
            self.notices.shown.insert(area, entered);
            if self.voice {
                self.speech = Some(text.to_owned());
            }
        }
        Some(text)
    }

    /// The coaching window for a town arrival expires after 60 seconds, but
    /// the player is still in town. Don't use the time-limited UI location.
    #[cfg(windows)]
    pub fn checklist_summary(&self, now: u64) -> (&'static str, usize, usize) {
        let log = &self.sensing;
        if log.status == "paused" {
            return ("paused", 0, 0);
        }
        if log.status != "watching" || (log.historical && self.recovery.is_none()) || log.manual {
            return ("waiting", 0, 0);
        }
        if log.loading {
            return ("loading", 0, 0);
        }
        if self.journal.locked() {
            return ("identity", 0, 0);
        }
        if matches!(self.location, Place::Town(_)) && self.automatic_place {
            return ("town", 0, 0);
        }
        if !self.checklist_field() {
            return ("waiting", 0, 0);
        }
        if let Some(why) = self.journal.unavailable_reason(&log.area) {
            return (why, 0, 0);
        }
        let filtered = self.journal.filtered_pending();
        let Some(map) = self.checklist(now) else {
            return (
                if filtered == 0 { "empty" } else { "filtered" },
                0,
                filtered,
            );
        };
        let pending = map.rows.iter().filter(|r| !r.done).count();
        (
            if pending == 0 { "undo" } else { "ready" },
            pending,
            filtered,
        )
    }

    // Local UI only. Do not route these clicks through conversation actions
    // that cancel inference, stop speech, or switch the coaching topic.
    pub fn checklist_click(&mut self, token: crate::journal::ChecklistToken, now: u64) -> bool {
        self.checklist_field() && self.journal.checklist_click(token, now)
    }

    #[cfg(windows)]
    pub fn muted(&self) -> bool {
        self.muted
    }

    #[cfg(windows)]
    pub fn scene_scope(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.session,
            self.journal.active_profile(),
            self.journal.revision(),
            self.threads.revision
        )
    }

    pub fn new(game: A) -> Self {
        let mut eng = Self {
            journal: crate::journal::Journal::new(game.atlas()),
            game,
            sensing: Sensing::default(),
            recovery: None,
            last_field: None,
            in_field: false,
            automatic_place: false,
            location: Place::Unknown,
            reward: Reward::Unsure,
            note: String::new(),
            deaths: vec![],
            spoken: vec![],
            quiet_until: 0,
            muted: false,
            #[cfg(windows)]
            notices: FieldNotices::default(),
            reward_sent: false,
            review_sent: false,
            town_used: false,
            history: vec![],
            threads: chats::Threads::default(),
            trace: vec![],
            topic: Topic::Reward,
            level: 0,
            since: 0,
            session: 1,
            last_tick: None,
            voice: false,
            speech: None,
            model: String::new(),
            ollama_history: Vec::new(),
            cloud: crate::deepseek::Cloud::default(),
            pending: None,
            preferences: Preferences::default(),
            ledger: Ledger::default(),
        };
        eng.welcome();
        eng
    }
    pub fn attach_models(&mut self, dir: &std::path::Path) {
        self.cloud.attach(dir);
        self.preferences
            .attach(dir, &mut self.cloud, &mut self.model);
        self.ledger.attach(dir);
    }
    fn welcome(&mut self) {
        record(&mut self.history, 0, "coach", chats::WELCOME);
    }
    /// Transfer an idle older session through a private pipe during a local upgrade.
    /// No previous location is trusted as a new arrival.
    pub fn inherit_idle(&mut self, previous: Snapshot) -> std::io::Result<u64> {
        if previous.campaign.profile != 0
            || previous.game != self.game.name()
            || previous.deaths != 0
            || previous.thinking
            || previous.waiting.is_some()
            || previous.reward != "unsure"
            || previous.elapsed > 31_536_000
            || previous.history.len() > MAX_HISTORY
            || previous.trace.len() > MAX_HISTORY
            || previous
                .history
                .iter()
                .chain(&previous.trace)
                .any(|e| e.at > previous.elapsed)
        {
            return Err(std::io::Error::other("Expected an idle earlier session"));
        }
        self.history = previous.history;
        self.sensing.events = previous.sensing.events;
        self.trace = previous.trace;
        self.session = previous.session;
        self.note = previous.note;
        self.voice = previous.voice;
        self.muted = previous.muted;
        self.model = previous.model;
        self.level = previous.level;
        self.topic = match previous.topic.as_str() {
            "gear" => Topic::Gear,
            "death" => Topic::Death,
            _ => Topic::Reward,
        };
        let elapsed = previous.elapsed * SECOND;
        self.quiet_until = elapsed + previous.quiet_left.min(900) * SECOND;
        self.spoken = self
            .history
            .iter()
            .filter(|row| row.kind == "alert")
            .map(|row| row.at * SECOND)
            .collect();
        Ok(elapsed)
    }
    fn mark(&mut self, t: u64, what: &str) {
        record(&mut self.trace, t, "event", what);
    }
    fn clear_zone(&mut self) {
        self.last_field = None;
        self.deaths.clear();
        self.review_sent = false;
    }
    fn forget_area(&mut self) {
        self.revoke_recovery();
        #[cfg(windows)]
        {
            self.notices.pending = None;
        }
        self.in_field = false;
        self.sensing.area.clear();
        self.sensing.area_at.clear();
        self.sensing.area_level = 0;
        self.sensing.loading = false;
        self.sensing.historical = false;
    }

    /// Discard the previous player's short-lived context. Keep user choices
    /// such as muted, quiet time, model and the global interruption budget.
    fn clear_player(&mut self) {
        #[cfg(windows)]
        self.notices.shown.clear();
        self.ollama_history.clear();
        self.journal.reset();
        self.pending = None;
        self.cloud.clear_context();
        self.speech = None;
        self.note.clear();
        self.location = Place::Unknown;
        self.automatic_place = false;
        self.town_used = false;
        self.reward = Reward::Unsure;
        self.reward_sent = false;
        self.last_tick = None;
        self.clear_zone();
        self.forget_area();
        self.sensing.last_level.clear();
        self.sensing.manual = false;
        self.sensing.recent.clear();
        self.history.clear();
        self.threads = chats::Threads::default();
        self.trace.clear();
        self.topic = Topic::Reward;
        self.level = 0;
        self.welcome();
    }

    /// Rebuild only a verified live field, on explicit confirmation of the
    /// current slot or fresh identification after a login boundary. Never
    /// copy old click tokens, deadlines, manual reports or town triggers.
    fn confirmed(&mut self, retain_field: bool, t: u64) {
        let recovery = self
            .recovery
            .filter(|(_, slot)| Some(*slot) == self.journal.recovery_slot());
        let field = if retain_field && (self.live_field() || recovery.is_some()) {
            self.last_field.take().map(|id| {
                (
                    id,
                    std::mem::take(&mut self.sensing.area),
                    std::mem::take(&mut self.sensing.area_at),
                    self.sensing.area_level,
                )
            })
        } else {
            None
        };
        self.clear_player();
        if let Some((id, area, at, level)) = field {
            if let Some((client, _)) = recovery {
                self.recover_field(client, id, area, level, at);
                return;
            }
            self.journal.visit(&id, &area, false, true, t);
            self.sensing.area = area;
            self.sensing.area_at = at;
            self.sensing.area_level = level;
            self.last_field = Some(id);
            self.automatic_place = true;
            self.in_field = true;
            self.location = Place::Field;
        }
    }

    pub fn source(&mut self, status: &str, now: u64) -> bool {
        if self.sensing.status == status {
            return false;
        }
        let changed = !self.sensing.status.is_empty();
        let reset = changed && !self.journal.name().is_empty();
        if changed {
            self.cloud.clear_context();
            self.pending = None;
            self.ollama_history.clear();
            self.threads.clear_providers();
            self.journal.session_boundary();
            if reset {
                self.clear_player();
            }
        }
        self.sensing.status = status.into();
        self.journal.clear_route();
        self.sensing.recent.clear();
        self.forget_area();
        self.sensing.last_level.clear();
        if changed {
            let msg = match status {
                "watching" => "已连接日志 · 从新记录开始",
                "paused" => "已暂停日志 · 可手动报点",
                "reopening" => "日志已更换 · 重新定位",
                _ => "日志暂不可读 · 等待重连",
            };
            self.mark(now - self.since, msg);
        }
        if self.automatic_place {
            self.location = Place::Unknown;
            self.speech = None;
            self.clear_zone();
            self.automatic_place = false;
            return true;
        }
        reset
    }

    /// A bounded, read-only recap, separate from the active session's trace.
    pub fn recap(&mut self, signal: &Signal, at: &str) {
        let list = &mut self.sensing.recent;
        let label = match signal {
            Signal::Session => {
                list.clear();
                return;
            }
            Signal::Zone { name, .. } => format!("进入{name}"),
            Signal::Fact { text, .. } => text.clone(),
            Signal::Down { pair: false, .. } => "阵亡记录".to_string(),
            Signal::Rank { description, .. } => description
                .split(" · ")
                .next()
                .unwrap_or_default()
                .to_string(),
            _ => return,
        };
        if list.len() == 4 {
            list.remove(0);
        }
        list.push(campfire_protocol::PastEvent {
            at: at.to_owned(),
            label,
        });
    }
    /// Returns true when any speech in progress needs to stop.
    pub fn observe(&mut self, signal: Signal, live: bool, now: u64) -> bool {
        use Signal::*;
        let t = now - self.since;
        let movement = matches!(signal, Session | Travel | Uncertain | Zone { .. });
        #[cfg(windows)]
        let departure = if !live || !matches!(signal, Travel | Zone { .. }) {
            None
        } else if self.sensing.loading {
            self.tactics_departure()
        } else if self.tactics_context(now).0 == campfire_protocol::tactics::Context::Town {
            Some(self.map_epoch())
        } else {
            None
        };
        if movement {
            self.revoke_recovery();
        }
        let interrupt = movement && (live || self.automatic_place);
        if interrupt {
            self.speech = None;
            if self.pending.take().is_some() | self.cloud.cancel_chat() {
                self.mark(t, "区域已变，忽略上次模型回答");
            }
            if matches!(signal, Session | Uncertain) {
                self.cloud.clear_context();
                self.ollama_history.clear();
                self.threads.clear_providers();
            } else {
                self.cloud.dialogue.discard_unanswered();
                self.threads.discard_unanswered();
            }
            self.location = Place::Unknown;
            self.automatic_place = true;
            self.sensing.manual = false;
            self.last_tick = None;
        }
        if live && matches!(signal, Session | Zone { .. }) {
            self.sensing.recent.clear();
        }
        if live
            && !matches!(
                signal,
                Travel | Session | Uncertain | Down { pair: true, .. } | Peer(_)
            )
        {
            self.sensing.events += 1;
        }
        match signal {
            Session | Uncertain | Travel => {
                self.journal.depart();
                if !matches!(signal, Travel) {
                    self.journal.clear_route();
                }
                if matches!(signal, Session) {
                    self.journal.session_boundary();
                    self.sensing.last_level.clear();
                    if live {
                        self.clear_player();
                    }
                }
                let moving = matches!(signal, Travel);
                let starting = moving && !self.sensing.loading;
                self.forget_area();
                self.sensing.loading = moving && live;
                if !moving {
                    self.clear_zone();
                }
                if live && (starting || !moving) {
                    self.mark(
                        t,
                        match signal {
                            Travel => "日志 · 切换区域，暂停提醒",
                            Session => "日志 · 客户端切换，等待定位",
                            _ => "日志 · 未能核对区域，暂停提醒",
                        },
                    );
                }
            }
            Zone {
                id,
                name,
                level,
                safe,
                at,
            } => {
                self.sensing.area = name.clone();
                self.journal.visit(&id, &name, safe, live, t);
                #[cfg(windows)]
                {
                    self.notices.pending = None;
                    if live
                        && !safe
                        && !self.muted
                        && self.quiet_until <= t
                        && !self.journal.locked()
                        && let Some((area, text)) = self.journal.route_notice()
                        && self
                            .notices
                            .shown
                            .get(area)
                            .is_none_or(|last| now.saturating_sub(*last) >= 60 * SECOND)
                    {
                        self.notices.pending = Some((now, area, text));
                    }
                }
                self.sensing.area_level = level;
                self.sensing.area_at = at;
                self.sensing.loading = false;
                self.sensing.historical = !live;
                self.in_field = !safe;
                if !safe {
                    if self.last_field.as_ref() != Some(&id) {
                        self.clear_zone()
                    }
                    self.last_field = Some(id);
                }
                if live {
                    let effect = if safe {
                        self.location = Place::Town(t);
                        self.town_used = false;
                        "确认回城"
                    } else {
                        self.location = Place::Field;
                        "暂停打扰"
                    };
                    self.mark(t, &format!("日志 · {name} · {level} 级区域 · {effect}"));
                }
            }
            Rank { description, actor } => {
                let was_locked = self.journal.locked();
                let result = self.journal.recognize(actor, live, false);
                if matches!(result, Recognition::Unknown) {
                    return false;
                }
                let changed = matches!(result, Recognition::Changed);
                if changed {
                    self.confirmed(was_locked, t);
                    self.mark(t, "已自动识别角色");
                }
                self.mark(t, &format!("日志 · 升级 · {description}"));
                self.sensing.last_level = description;
                return changed;
            }
            Peer(name) => {
                if self.journal.peer(name) {
                    self.clear_player();
                    self.mark(t, "检测到队友同名 · 请核对角色档案");
                    return true;
                }
            }
            Down { name, pair: true } => {
                let was_locked = self.journal.locked();
                match self.journal.down(&name, live) {
                    Recognition::Unknown => return false,
                    Recognition::Changed => {
                        self.confirmed(was_locked, t);
                        self.mark(t, "已自动识别角色");
                    }
                    Recognition::Same => {}
                }
                self.speech = None;
                self.pending = None;
                self.cloud.cancel_chat();
                if self.in_field && self.last_field.is_some() {
                    self.location = Place::Field;
                    self.death(t, "日志 · 记录一次阵亡")
                } else {
                    self.mark(t, "日志 · 阵亡，区域不明，未计入复盘");
                }
                return true;
            }
            Fact { text, .. } if live => self.mark(t, &format!("日志 · {text}")),
            _ => {}
        }
        #[cfg(windows)]
        if movement {
            self.notices.tactics_departure = departure.map(|from| (from, self.map_epoch()));
        }
        interrupt
    }
    fn death(&mut self, t: u64, label: &str) {
        self.topic = Topic::Death;
        self.level = 0;
        if self.deaths.last().is_none_or(|prev| t - prev >= SECOND) {
            self.deaths.push(t);
            self.mark(t, label);
        }
    }
    fn recall(&self, input: &str) -> Option<String> {
        let log = &self.sensing;
        match input.trim_end_matches(['。', '？', '?', '!', '！']) {
            "我在哪" | "我在哪儿" | "我在哪里" | "我现在在哪" | "现在在哪" | "我在什么地图" => {
                Some(if log.manual {
                    match self.location {
                        Place::Town(_) => "你上次报点说回城了，我还没看到新的区域记录。",
                        Place::Field => "你上次报点在野外，我还没看到新的区域记录。",
                        _ => "你上次说在换图，我还不能确定位置。",
                    }
                    .into()
                } else if log.loading {
                    "刚收到切图信号，还在等加载完成。".into()
                } else if log.area.is_empty() {
                    "还没读到能确认的区域记录。下次切图时我再看。".into()
                } else {
                    let remark = if log.restored {
                        "这是本次登录中、篝火启动前进入的地图，已核对并恢复本图清单。"
                    } else if log.historical {
                        "这是监听前的记录，当前位置还要等下一次切图确认。"
                    } else {
                        "我看不到你在图里的具体位置。"
                    };
                    format!(
                        "最近一次记录是 {} 进入「{}」，区域等级 {}。{remark}",
                        &log.area_at[5..],
                        log.area,
                        log.area_level
                    )
                })
            }
            "我几级" | "我几级了" | "我现在几级" | "我多少级了" => {
                Some(if log.last_level.is_empty() {
                    "还没看到升级记录。地图等级不能用来推算角色等级。".into()
                } else {
                    format!(
                        "上次升级记录是「{}」。如果换过角色，当前等级还要再核对。",
                        log.last_level
                    )
                })
            }
            "刚才发生了什么" | "刚才发生了啥" | "你看到了什么" | "你看到了啥" =>
            {
                let mut recent = self
                    .trace
                    .iter()
                    .rev()
                    .filter_map(|e| e.text.strip_prefix("日志 · "))
                    .take(3)
                    .collect::<Vec<_>>();
                recent.reverse();
                Some(if recent.is_empty() && !log.recent.is_empty() {
                    let past = log
                        .recent
                        .iter()
                        .map(|e| e.label.as_str())
                        .collect::<Vec<_>>()
                        .join(" → ");
                    format!("监听前的几条记录是「{past}」。我还在等新的游戏事件。")
                } else if recent.is_empty() {
                    "本局还没有新的游戏事件。".into()
                } else {
                    format!("刚才按顺序记下了这些。{}", recent.join(" → "))
                })
            }
            _ => None,
        }
    }
    fn choose(&self, t: u64) -> Option<Candidate> {
        if !self.note.is_empty() {
            return Some(Candidate::Note);
        }
        if matches!(self.reward, Reward::Pending(at) if t-at<600*SECOND) && !self.reward_sent {
            return Some(Candidate::Reward);
        }
        if self.deaths.len() >= 3 && !self.review_sent {
            return Some(Candidate::Review);
        }
        if self.journal.candidate(t).is_some() {
            return Some(Candidate::Map);
        }
        None
    }
    // Every timer and command re-evaluates current evidence; no old callback can fire.
    fn decision(&self, t: u64) -> (&'static str, &'static str, Option<u64>) {
        if self.muted {
            return ("已静音", "只回答你主动提出的问题。", None);
        }
        if self.quiet_until > t {
            return ("专注中", "暂停主动提醒，待办仍然保留。", None);
        }
        if self.choose(t).is_none() {
            if self.reward_sent && matches!(self.reward, Reward::Pending(_)) {
                return ("已提醒", "这项奖励已经提过，不再重复提醒。", None);
            }
            if matches!(self.reward, Reward::Pending(_)) {
                return ("仅记录", "这条确认已超过 10 分钟，等你重新核对。", None);
            }
            if self.review_sent {
                return ("已邀请复盘", "等你想聊时再继续。", None);
            }
            if !self.deaths.is_empty() {
                return ("保持安静", "同区 8 分钟内不足 3 次阵亡，先不打断。", None);
            }
            return if self.reward == Reward::Unsure {
                ("保持安静", "奖励尚未核对，不能断定有遗漏。", None)
            } else {
                ("保持安静", "当前没有需要提醒的事项。", None)
            };
        }
        let Place::Town(arrived) = self.location else {
            return ("等待回城", "有待办。野外或位置未知时不打扰。", None);
        };
        if self.town_used {
            return ("本次已处理", "下次回城再检查，不会连发。", None);
        }
        if t - arrived > WINDOW {
            return ("等待下次回城", "回城信号已过期，不猜测当前位置。", None);
        }
        if self
            .spoken
            .iter()
            .rev()
            .take(2)
            .filter(|&&x| t - x < SILENCE)
            .count()
            >= 2
        {
            return ("提醒冷却", "15 分钟内已提醒两次，等下次回城。", None);
        }
        if self.spoken.last().is_some_and(|&x| t - x < COOLDOWN) {
            return ("提醒冷却", "距上次提醒不足 5 分钟，本次回城不补发。", None);
        }
        if t - arrived < SETTLE {
            return (
                "等待停稳",
                "回城满 8 秒会再检查一次，进图即取消。",
                Some(SETTLE - (t - arrived)),
            );
        }
        ("可以提醒", "已确认回城，且未触发冷却。", Some(0))
    }

    #[cfg(test)]
    pub fn tick(&mut self, seconds: u64) {
        self.tick_ms(seconds * SECOND)
    }
    pub fn alert_due(&self, now: u64) -> bool {
        matches!(self.location, Place::Town(_)) && self.decision(now - self.since).2 == Some(0)
    }
    pub fn cloud_guard(&mut self, was_enabled: bool) {
        if was_enabled && !self.cloud.enabled {
            self.threads.clear_providers();
        }
        if !self.cloud.enabled && self.preferences.info.startup == Startup::Deepseek {
            self.preferences.off();
        }
    }
    pub fn tick_ms(&mut self, now: u64) {
        self.threads.expire(now - self.since);
        let was_enabled = self.cloud.enabled;
        if let Some(reply) = self.cloud.poll(now - self.since) {
            self.ledger.record(Provider::Deepseek, &reply);
            record(&mut self.history, now - self.since, "coach", &reply.text);
        }
        self.cloud_guard(was_enabled);
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(reply) => {
                    self.pending = None;
                    self.ledger.record(Provider::Ollama, &reply);
                    if reply.complete() {
                        record(
                            &mut self.ollama_history,
                            now - self.since,
                            "coach",
                            &reply.text,
                        );
                    }
                    record(&mut self.history, now - self.since, "coach", &reply.text);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                _ => {}
            }
        }
        if self.last_tick == Some(now) {
            return;
        }
        self.last_tick = Some(now);
        let t = now - self.since;
        self.deaths.retain(|d| t - *d < DEATH_WINDOW);
        self.spoken.retain(|s| t - *s < SILENCE);
        let (status, _, left) = self.decision(t);
        if matches!(self.location,Place::Town(a) if t-a>=SETTLE)
            && self.choose(t).is_some()
            && (status == "提醒冷却" || self.muted || self.quiet_until > t)
        {
            self.town_used = true;
        }
        if left != Some(0) {
            return;
        }
        self.cloud.dialogue.discard_unanswered();
        let (msg, origin) = match self.choose(t).unwrap() {
            Candidate::Note => (
                format!(
                    "回城啦。你让我记着的事是「{}」。",
                    std::mem::take(&mut self.note)
                ),
                "按约定提醒",
            ),
            Candidate::Reward => {
                self.reward_sent = true;
                (
                    "之前说没拿的那项永久奖励，现在要看一眼吗？".into(),
                    "已核对未领，提醒一次",
                )
            }
            Candidate::Review => {
                self.review_sent = true;
                let text = "刚才这里记了几次阵亡。要一起看看死亡回放吗？";
                self.coach_line(CoachLine::template("阵亡复盘", text), t);
                (text.into(), "同区 8 分钟内至少 3 次阵亡")
            }
            Candidate::Map => {
                self.topic = Topic::Reward;
                self.level = 1;
                let (text, public) = self.journal.notify(t);
                if let Some(line) = public {
                    self.coach_line(line, t);
                }
                (text, "按地图清单核对一次 · 领取状态由你确认")
            }
        };
        record(&mut self.history, t, "alert", &msg);
        if self.voice {
            self.speech = Some(msg);
        }
        self.mark(t, origin);
        self.spoken.push(t);
        self.town_used = true;
    }

    fn coach_line(&mut self, line: CoachLine, t: u64) {
        if self.model.is_empty() {
            self.cloud.dialogue.coach(line, t);
        }
    }
    fn guide(&mut self, t: u64, level: u8) {
        self.level = level;
        if self.topic == Topic::Reward
            && (self.reward == Reward::Unsure || !self.journal.focus.is_empty())
            && let Some(line) = self.journal.guide(level, t)
        {
            record(&mut self.history, t, "evidence", &line.text);
            self.coach_line(line, t);
            return;
        }
        let line = self
            .game
            .teach(self.topic, level, self.reward == Reward::Done);
        record(&mut self.history, t, "coach", line);
        self.coach_line(CoachLine::template("攻略提示", line), t);
    }
    #[cfg(test)]
    pub fn update(&mut self, action: Action, seconds: u64) -> Snapshot {
        self.update_ms(action, seconds * SECOND)
    }
    pub fn update_ms(&mut self, action: Action, now: u64) -> Snapshot {
        use Action::*;
        let mut t = now - self.since;
        let (action, find) = match action {
            Chat(cmd) => self.chat_action(cmd, t),
            other => (other, None),
        };
        if !matches!(action, State | Voice(_) | ModelStartup(_) | ClearContext) {
            self.speech = None;
            if self.pending.take().is_some() | self.cloud.cancel_chat() {
                self.mark(t, "场景或请求已变，忽略上次模型回答");
            }
        }
        // Do not echo a credential pasted into a general-purpose input or
        // include it in a later local/remote model prompt.
        let action = match action {
            Say(ref raw) | Model(ref raw) | ModelAuto(ref raw) | Note(ref raw)
                if campfire_protocol::credential::looks_like_key(raw) =>
            {
                record(
                    &mut self.history,
                    t,
                    "evidence",
                    "已拦截疑似密钥。请只在模型设置的密钥框里填写。",
                );
                State
            }
            other => other,
        };
        let mut typed = false;
        let action = if let Say(raw) = action {
            typed = true;
            let input = raw.trim().chars().take(320).collect::<String>();
            record(&mut self.history, t, "user", &input);
            if let Some(parsed) = self.game.parse(&input) {
                if self.topic == Topic::Reward
                    && self.journal.ambiguous
                    && matches!(parsed, Collected | Pending | Unsure | Skip)
                {
                    record(
                        &mut self.history,
                        t,
                        "evidence",
                        "刚才有不止一项。请在地图清单里点对应的那一项，我先不改进度。",
                    );
                    State
                } else if self.topic == Topic::Reward
                    && !self.journal.focus.is_empty()
                    && matches!(parsed, Collected | Pending | Unsure | Skip)
                {
                    let status = match parsed {
                        Collected => "done",
                        Pending => "pending",
                        Skip => "skipped",
                        _ => "unsure",
                    };
                    Mark(format!(
                        "{}:{}:{status}",
                        self.journal.revision(),
                        self.journal.focus
                    ))
                } else {
                    parsed
                }
            } else if let Some(reply) = self.recall(&input) {
                record(&mut self.history, t, "evidence", &reply);
                State
            } else if let Some((reply, progress, public)) = self.journal.query(&input, t) {
                self.topic = Topic::Reward;
                self.level = progress;
                record(&mut self.history, t, "evidence", &reply);
                self.cloud.dialogue.discard_guide();
                if let Some(line) = public {
                    self.coach_line(line, t);
                }
                State
            } else if self.cloud.enabled {
                if let Some(topic) = self.game.topic(&input) {
                    self.topic = topic;
                }
                self.level = 1;
                let town = self.automatic_place
                    && !self.in_field
                    && self.sensing.status == "watching"
                    && !self.sensing.loading
                    && !self.sensing.manual
                    && !self.sensing.historical;
                let area = (self.live_field() || town)
                    .then(|| self.journal.verified_area())
                    .flatten();
                let deaths = self
                    .deaths
                    .iter()
                    .filter(|&&d| t.saturating_sub(d) < DEATH_WINDOW)
                    .count();
                self.cloud
                    .ask(&input, self.game.name(), area, town, deaths, t);
                State
            } else if !self.model.is_empty() {
                if let Some(topic) = self.game.topic(&input) {
                    self.topic = topic;
                }
                self.level = 1;
                // Drop a cancelled/failed question. Keep only complete exchanges
                // from this model, bounded to six messages including this input.
                if self.ollama_history.last().is_some_and(|m| m.kind == "user") {
                    self.ollama_history.pop();
                }
                let excess = self.ollama_history.len().saturating_sub(5);
                self.ollama_history.drain(..excess);
                record(&mut self.ollama_history, t, "user", &input);
                self.pending = Some(crate::model::ask(
                    &self.model,
                    self.game.name(),
                    &self.ollama_history,
                    self.deaths.len(),
                ));
                State
            } else if let Some(topic) = self.game.topic(&input) {
                self.topic = topic;
                Hint
            } else {
                record(
                    &mut self.history,
                    t,
                    "coach",
                    "我现在能一起核对支线奖励、复盘阵亡、比较换装。你想先聊哪一个？也可以让我记一件回城要做的事。",
                );
                State
            }
        } else {
            action
        };
        if !matches!(action, State) {
            self.last_tick = None;
        }
        if matches!(action, Town | Explore | Loading | Death) {
            self.revoke_recovery();
            self.cloud.dialogue.discard_unanswered();
            self.threads.discard_unanswered();
            #[cfg(windows)]
            {
                self.notices.pending = None;
            }
            self.journal.invalidate_checklist();
            self.automatic_place = false;
            self.sensing.manual = true;
            self.sensing.loading = false;
        }
        let automatic = matches!(action, ModelAuto(_));
        match action {
            State | Stop | Watch(_) | CheckUpdate | InstallUpdate(_) | Overlay(_)
            | OverlayDemo(_) | OverlayPriority(_) => {}
            Mark(value) => {
                if let Some((key, status)) = self.journal.scoped_mark(&value)
                    && let Some(text) = self.journal.mark(key, status, t)
                {
                    self.cloud.dialogue.discard_unanswered();
                    self.threads.discard_unanswered();
                    self.mark(t, &text);
                    if typed {
                        record(&mut self.history, t, "evidence", &text)
                    }
                    self.topic = Topic::Reward;
                    self.level = 0;
                }
            }
            Clue(key) => {
                if let Some(line) = self.journal.clue(&key, 1) {
                    self.topic = Topic::Reward;
                    self.level = 1;
                    record(&mut self.history, t, "evidence", &line.text);
                    self.coach_line(line, t);
                }
            }
            Profile(slot) => {
                if let Some(text) = self.journal.profile(&slot) {
                    self.clear_player();
                    self.mark(t, &text);
                }
            }
            DeleteProfile(input) => {
                if let Some(current) = self.journal.delete_profile(&input) {
                    if current {
                        self.clear_player();
                    }
                    self.mark(t, "已删除本机档案");
                }
            }
            AllowProfileCreation(revision) => self.journal.allow_creation(&revision),
            BindProfile(input) => {
                if let Some(message) = self.journal.bind(&input) {
                    // bind() is revision-checked and never selects another
                    // slot. Unlinking still discards the entire old visit.
                    self.confirmed(!self.journal.name().is_empty(), t);
                    self.mark(t, message);
                }
            }
            AutoSwitch(on) => {
                if self.journal.auto_switch(on) {
                    self.clear_player();
                    self.mark(
                        t,
                        if on {
                            "自动切档 · 等待角色信息"
                        } else {
                            "已固定当前档案"
                        },
                    );
                }
            }
            AutoCheck(on) => {
                self.journal.auto(on);
                self.mark(
                    t,
                    if on {
                        "已开启地图核对提醒"
                    } else {
                        "只提醒你明确标记未领的事项"
                    },
                );
            }
            Voice(on) => {
                self.voice = on;
                if !on {
                    self.speech = None;
                }
            }
            ClearContext => {
                self.cloud.clear_context();
                self.threads.clear_providers();
            }
            Deepseek(change) => {
                let invalidate = !matches!(change.operation, Operation::Test);
                let auto = matches!(
                    change.operation,
                    Operation::EnableAuto | Operation::EnableAutoContext
                );
                if !matches!(change.operation, Operation::Delete | Operation::Test)
                    || (matches!(change.operation, Operation::Delete)
                        && self.preferences.info.startup != Startup::Ollama)
                {
                    self.preferences.off();
                }
                self.cloud.configure(change);
                if invalidate || !self.cloud.enabled {
                    self.threads.clear_providers();
                }
                if self.cloud.enabled {
                    self.model.clear();
                    self.ollama_history.clear();
                    if auto {
                        self.preferences
                            .choose(Startup::Deepseek, &self.cloud, &self.model);
                    }
                }
            }
            ModelStartup(startup) => {
                self.preferences.choose(startup, &self.cloud, &self.model);
            }
            Model(name) | ModelAuto(name) => {
                self.threads.clear_providers();
                self.cloud.disable();
                self.ollama_history.clear();
                self.model = if crate::model::startup::local_model(&name) {
                    name
                } else {
                    String::new()
                };
                let startup = if automatic && !self.model.is_empty() {
                    Startup::Ollama
                } else {
                    Startup::Off
                };
                self.preferences.choose(startup, &self.cloud, &self.model);
                self.mark(
                    t,
                    if self.model.is_empty() {
                        "已切回本地规则"
                    } else {
                        "已选择本机 Ollama"
                    },
                );
            }
            Reset => {
                self.cloud.clear_context();
                self.threads = chats::Threads::default();
                #[cfg(windows)]
                {
                    self.notices = FieldNotices::default();
                }
                self.ollama_history.clear();
                self.journal.session_boundary();
                self.journal.reset();
                self.revoke_recovery();
                self.sensing = Sensing {
                    status: self.sensing.status.clone(),
                    ..Sensing::default()
                };
                self.last_field = None;
                self.in_field = false;
                self.automatic_place = false;
                self.since = now;
                self.session += 1;
                t = 0;
                self.location = Place::Unknown;
                self.reward = Reward::Unsure;
                self.note.clear();
                self.deaths.clear();
                self.spoken.clear();
                self.review_sent = false;
                self.reward_sent = false;
                self.town_used = false;
                self.quiet_until = 0;
                self.history.clear();
                self.trace.clear();
                self.topic = Topic::Reward;
                self.level = 0;
                self.welcome();
            }
            Town => {
                if !matches!(self.location,Place::Town(at) if t-at<=WINDOW) {
                    self.location = Place::Town(t);
                    self.town_used = false;
                    self.mark(t, "已回城 · 开始确认停留");
                }
            }
            Explore => {
                self.location = Place::Field;
                self.mark(t, "进入野外 · 暂停打扰");
            }
            Loading => {
                self.journal.clear_route();
                self.location = Place::Unknown;
                self.clear_zone();
                self.forget_area();
                self.mark(t, "切换区域 · 重置同区计数");
            }
            Death => {
                self.location = Place::Field;
                self.death(t, "记录一次阵亡");
            }
            Pending | Unsure | Collected | Skip => {
                self.journal.focus.clear();
                self.journal.ambiguous = false;
                self.topic = Topic::Reward;
                self.level = 0;
                let (reward, label) = match action {
                    Pending => (Reward::Pending(t), "确认永久奖励未领"),
                    Collected => (Reward::Done, "奖励已领 · 移除提醒"),
                    Skip => (Reward::Skipped, "主动跳过此奖励"),
                    _ => (Reward::Unsure, "回到待核对状态"),
                };
                if !matches!(self.reward, Reward::Pending(_)) {
                    self.reward_sent = false;
                }
                self.reward = reward;
                self.mark(t, label);
            }
            Quiet => {
                self.quiet_until = t + SILENCE;
                self.mark(t, "暂停主动提醒 15 分钟");
            }
            Resume => {
                self.quiet_until = 0;
                self.mark(t, "恢复主动提醒");
            }
            Mute => {
                self.muted = true;
                self.mark(t, "主动提醒已关闭");
            }
            Unmute => {
                self.muted = false;
                self.mark(t, "主动提醒已开启");
            }
            Hint | More | Answer => {
                let (level, what) = match action {
                    Hint => (1, "帮我看看"),
                    More => ((self.level + 1).min(3), "再提示一点"),
                    _ => (3, "直接说"),
                };
                if !typed {
                    record(&mut self.history, t, "user", what);
                }
                self.guide(t, level);
            }
            Note(raw) => {
                self.note = raw.trim().chars().take(80).collect();
                let line = if self.note.is_empty() {
                    "已取消回城约定。".to_string()
                } else {
                    format!("记下了。回城时提醒你「{}」。", self.note)
                };
                record(&mut self.history, t, "coach", &line);
                self.mark(t, "更新回城约定");
            }
            Say(_) | Chat(_) => unreachable!(),
        }
        self.tick_ms(now);
        let (decision, reason, waiting) = self.decision(t);
        Snapshot {
            chat: Some(self.chat_state(find)),
            perception: None,
            tactics_open: None,
            overlay: None,
            update: String::new(),
            campaign: self.journal.snapshot(t),
            sensing: self.sensing.clone(),
            session: self.session,
            elapsed: t / SECOND,
            game: self.game.name().to_string(),
            location: match self.location {
                Place::Field => "field",
                Place::Town(a) if t - a <= WINDOW => "town",
                _ => "unknown",
            }
            .into(),
            reward: match self.reward {
                Reward::Pending(_) => "pending",
                Reward::Unsure => "unsure",
                Reward::Done => "done",
                Reward::Skipped => "skipped",
            }
            .into(),
            deaths: self.deaths.len(),
            muted: self.muted,
            model: self.model.clone(),
            deepseek: Some(self.cloud.info()),
            model_settings: Some(self.preferences.info.clone()),
            usage: Some(self.ledger.report()),
            thinking: self.pending.is_some() || self.cloud.thinking(),
            voice: self.voice,
            quiet_left: self.quiet_until.saturating_sub(t).div_ceil(SECOND),
            note: self.note.clone(),
            waiting: waiting.map(|ms| ms.div_ceil(SECOND)),
            decision: decision.into(),
            reason: reason.into(),
            history: self.history.clone(),
            trace: self.trace.clone(),
            topic: self.topic.key().into(),
            level: self.level,
        }
    }
}
#[cfg(test)]
mod tests;
