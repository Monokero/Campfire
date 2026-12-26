//! Strict, stateful decoder for the WeGame UTF-8 client log.
//! No general chat parsing. Strict system events only; no monster or server details leave here.
use crate::{engine::Signal, journal::valid_name};
use campfire_protocol::Character;

pub struct Event<'a> {
    pub at: &'a str,
    pub live: bool,
    pub signal: Signal,
}

struct Generation {
    tick: u64,
    id: String,
    level: u8,
}

#[derive(Default)]
pub struct Decoder {
    pid: Option<u32>,
    pending: Option<Generation>,
    defeat: Option<(String, u64)>,
    short: Option<(String, u64, bool)>,
    login: bool,
}

struct Row<'a> {
    pid: u32,
    tick: u64,
    at: &'a str,
    debug: bool,
    other: bool,
    text: &'a str,
}

fn row(line: &str) -> Option<Row<'_>> {
    let line = line.trim_start_matches('\u{feff}');
    let at = line.get(..19)?;
    if !at.bytes().zip(b"0000/00/00 00:00:00").all(|(c, f)| {
        if *f == b'0' {
            c.is_ascii_digit()
        } else {
            c == *f
        }
    }) {
        return None;
    }
    let mut parts = line.get(19..)?.strip_prefix(' ')?.splitn(4, ' ');
    let tick = parts.next()?.parse().ok()?;
    let hash = parts.next()?;
    if hash.is_empty() || hash.len() > 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let kind = parts.next()?.strip_prefix('[')?;
    if kind.is_empty() || !kind.bytes().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let (pid, text) = parts.next()?.strip_prefix("Client ")?.split_once("] ")?;
    Some(Row {
        pid: pid.parse().ok()?,
        at,
        tick,
        debug: kind == "DEBUG",
        other: !matches!(kind, "DEBUG" | "INFO"),
        text,
    })
}

/// Parse only the client header and a login boundary, never any message text.
pub(super) fn header(line: &str) -> Option<(u32, u64, &str, bool)> {
    let r = row(line)?;
    Some((
        r.pid,
        r.tick,
        r.at,
        !r.other && !r.debug && r.text.starts_with("Connected to "),
    ))
}

pub(super) fn channel(line: &str) -> bool {
    row(line).is_some_and(|r| {
        !r.other
            && !r.debug
            && (r.text.starts_with(": 当前聊天频道：") || r.text.starts_with(": 当前交易频道："))
    })
}

fn generation(text: &str, tick: u64) -> Option<Generation> {
    let (level, rest) = text
        .strip_prefix("Generating level ")?
        .split_once(" area \"")?;
    let (id, seed) = rest.split_once("\" with seed ")?;
    if id.is_empty() || id.len() > 80 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    seed.parse::<u64>().ok()?;
    Some(Generation {
        tick,
        id: id.into(),
        level: level.parse().ok()?,
    })
}

fn label(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= 35
        && s.chars()
            .all(|c| matches!(c,'\u{3400}'..='\u{9fff}'|'：'|'·'|' '|'（'|'）'|'-'|'0'..='9'))
}

fn area(text: &str) -> Option<&str> {
    let (name, rest) = text
        .strip_prefix("[LOADING SCREEN] (")?
        .split_once(") Duration = ")?;
    let duration = rest.strip_suffix(" seconds")?.parse::<f64>().ok()?;
    (duration.is_finite() && duration >= 0. && label(name)).then_some(name)
}

fn number(s: &str, end: &str) -> Option<u16> {
    s.strip_suffix(end)?.parse::<u16>().ok().filter(|&n| n > 0)
}

impl Decoder {
    pub fn parse<'a>(&mut self, line: &'a str, clock: Option<u64>) -> Option<Event<'a>> {
        let short = self.short.take();
        let Row {
            pid,
            at,
            tick,
            debug,
            other: false,
            text,
        } = row(line)?
        else {
            return None;
        };
        // CN client ticks are Windows uptime in ms. Both halves of a death
        // pair must be new, complete and timely. A stale half cannot prime it.
        let live =
            clock.is_some_and(|n| n == 0 || (tick <= n + 1500 && n.saturating_sub(tick) <= 12_000));
        let switched = self.pid.is_some_and(|old| old != pid);
        let connected = !debug && text.starts_with("Connected to ");
        if self.pid != Some(pid) || text == "[STARTUP] Game Start" || connected {
            *self = Self {
                pid: Some(pid),
                login: connected,
                ..Self::default()
            };
            if text == "[STARTUP] Game Start" || switched || connected {
                // A first generation can coincide with the process changing.
                if switched && debug {
                    self.pending = generation(text, tick);
                }
                return Some(Event {
                    at,
                    live,
                    signal: Signal::Session,
                });
            }
        }
        let signal = if debug && text.starts_with("Generating level ") {
            self.pending = generation(text, tick);
            Signal::Travel
        } else if (!debug && text.starts_with("Connecting to instance server at "))
            || (debug && text == "Got Instance Details from login server")
        {
            self.pending = None;
            Signal::Travel
        } else if !debug
            && self.pending.is_some()
            && !self.login
            && (text.starts_with(": 当前聊天频道：") || text.starts_with(": 当前交易频道："))
        {
            // Some clients reconnect via character selection without a PID
            // change. Keep the in-flight generation for its loading screen.
            self.login = true;
            self.defeat = None;
            Signal::Session
        } else if !debug && text.starts_with("[LOADING SCREEN]") {
            self.login = false;
            // One completion consumes at most one generation. Menu SCENE messages are irrelevant.
            let matched = self.pending.take().filter(|g| {
                tick.checked_sub(g.tick)
                    .is_some_and(|delta| delta <= 180_000)
            });
            match (matched, area(text)) {
                (Some(g), Some(name)) => {
                    let (name, safe) = super::ATLAS
                        .lookup(&g.id, name)
                        .unwrap_or((name, g.id == "HideoutSummit" && name == "藏身处：众神高原"));
                    Signal::Zone {
                        id: g.id,
                        name: name.into(),
                        level: g.level,
                        safe,
                        at: at.into(),
                    }
                }
                _ => Signal::Uncertain,
            }
        } else if !debug
            && (text.starts_with("[STREAMLINE] Shutdown")
                || text.starts_with("Abnormal disconnect:"))
        {
            self.pending = None;
            self.defeat = None;
            self.login = false;
            Signal::Session
        } else if !debug {
            let system = text.strip_prefix(": ")?;
            if let Some((name, previous, was_live)) = short
                && live == was_live
                && tick.checked_sub(previous).is_some_and(|delta| delta <= 100)
                && let Some(enemy) = system
                    .strip_prefix(&name)
                    .and_then(|s| s.strip_prefix(" 被 "))
                    .and_then(|s| s.strip_suffix(" 击败了。"))
                && !enemy.is_empty()
                && enemy.chars().count() <= 80
                && enemy
                    .chars()
                    .all(|c| c.is_alphanumeric() || "·， -()（）「」".contains(c))
            {
                Signal::Down { name, pair: true }
            } else {
                self.system(system, at, tick, live)?
            }
        } else {
            return None;
        };
        Some(Event { at, live, signal })
    }

    pub fn break_pair(&mut self) {
        self.short = None;
    }

    fn system(&mut self, text: &str, at: &str, tick: u64, live: bool) -> Option<Signal> {
        if let Some(name) = text
            .strip_suffix(" 进入了此区域。")
            .or_else(|| text.strip_suffix(" 离开了此区域。"))
        {
            return valid_name(name).then(|| Signal::Peer(name.into()));
        }
        if let Some(name) = text.strip_suffix(" 被击败了。") {
            if !valid_name(name)
                || self
                    .defeat
                    .as_ref()
                    .is_some_and(|(id, t)| name == id && tick.abs_diff(*t) < 2000)
            {
                return None;
            }
            self.defeat = Some((name.into(), tick));
            self.short = Some((name.into(), tick, live));
            return Some(Signal::Down {
                name: name.into(),
                pair: false,
            });
        }
        if let Some((prefix, n)) = text.split_once("）目前等级：") {
            let (name, class) = prefix.split_once('（')?;
            let level = n.trim().parse::<u8>().ok()?;
            if !(1..=100).contains(&level)
                || !valid_name(name)
                || !label(class)
                || !class.chars().all(|c| c.is_alphanumeric() || c == '·')
            {
                return None;
            }
            return Some(Signal::Rank {
                actor: Character {
                    name: name.into(),
                    class: class.into(),
                    level,
                },
                description: format!("{class} {level} 级 · {}", &at[5..16]),
            });
        }
        if let Some(rest) = text.strip_prefix("你得到了 ") {
            if let Some(n) = number(rest, " 点天赋点数。") {
                return Some(Signal::Fact {
                    kind: "passive_grant",
                    text: format!("获得天赋点数 × {n}"),
                });
            }
            if let Some(n) = number(rest, " 点武器组天赋点。") {
                return Some(Signal::Fact {
                    kind: "weapon_grant",
                    text: format!("获得武器组天赋点 × {n}"),
                });
            }
        }
        if let Some(n) = text
            .strip_prefix("鉴定了 ")
            .and_then(|s| number(s, " 件物品"))
        {
            return Some(Signal::Fact {
                kind: "identify",
                text: format!("鉴定物品 × {n}"),
            });
        }
        match text {
            "完成交易。" => Some(Signal::Fact {
                kind: "trade",
                text: "交易完成".into(),
            }),
            "取消交易。" => Some(Signal::Fact {
                kind: "trade_cancel",
                text: "交易取消".into(),
            }),
            _ => None,
        }
    }
}

/// Read-only aggregate for local compatibility checks. Never print names, source rows or paths.
pub fn audit(path: &std::path::Path) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader};
    let mut decoder = Decoder::default();
    let mut counts = std::collections::BTreeMap::<&str, u64>::new();
    let mut zones = std::collections::BTreeSet::new();
    let file = std::fs::File::open(path)?;
    let mut input = BufReader::new(file);
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 || !line.ends_with(b"\n") {
            break;
        }
        *counts.entry("lines").or_default() += 1;
        let Ok(s) = std::str::from_utf8(&line) else {
            *counts.entry("invalid_utf8").or_default() += 1;
            continue;
        };
        let Some(ev) = decoder.parse(s.trim_end_matches(['\r', '\n']), None) else {
            continue;
        };
        let key = match ev.signal {
            Signal::Zone { id, safe, .. } => {
                zones.insert(id);
                if safe { "town" } else { "field_or_other" }
            }
            Signal::Session => "session_boundary",
            Signal::Uncertain => "unmatched_load",
            Signal::Travel => continue,
            Signal::Down { pair: true, .. } => "death_detail",
            Signal::Down { .. } => "death",
            Signal::Peer(_) => "party_transition",
            Signal::Rank { .. } => "level",
            Signal::Fact { kind, .. } => kind,
        };
        *counts.entry(key).or_default() += 1;
    }
    counts.insert("unique_areas", zones.len() as u64);
    println!("{}", serde_json::to_string(&counts)?);
    Ok(())
}
