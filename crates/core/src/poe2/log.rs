//! Strict, stateful decoder for the WeGame UTF-8 client log.
//! No general chat parsing. A role can only be compared inside this decoder.
use crate::engine::Signal;
use std::hash::{BuildHasher, RandomState};

pub struct Event<'a> {
    pub at: &'a str,
    pub tick: u64,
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
    actor_key: RandomState,
    actor: Option<u64>,
    defeat: Option<(u64, u64)>,
}

struct Row<'a> {
    pid: u32,
    tick: u64,
    at: &'a str,
    debug: bool,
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
    let debug = match parts.next()? {
        "[INFO" => false,
        "[DEBUG" => true,
        _ => return None,
    };
    let (pid, text) = parts.next()?.strip_prefix("Client ")?.split_once("] ")?;
    Some(Row {
        pid: pid.parse().ok()?,
        at,
        tick,
        debug,
        text,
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
    pub fn parse<'a>(&mut self, line: &'a str) -> Option<Event<'a>> {
        let Row {
            pid,
            at,
            tick,
            debug,
            text,
        } = row(line)?;
        let switched = self.pid.is_some_and(|old| old != pid);
        if self.pid != Some(pid) || text == "[STARTUP] Game Start" {
            *self = Self {
                pid: Some(pid),
                ..Self::default()
            };
            if text == "[STARTUP] Game Start"
                || (switched && !text.starts_with("Generating level "))
            {
                return Some(Event {
                    at,
                    tick,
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
        } else if !debug && text.starts_with("[LOADING SCREEN]") {
            // One completion consumes at most one generation. Menu SCENE messages are irrelevant.
            let matched = self.pending.take().filter(|g| {
                tick.checked_sub(g.tick)
                    .is_some_and(|delta| delta <= 180_000)
            });
            match (matched, area(text)) {
                (Some(g), Some(name)) => {
                    let safe = matches!(
                        (g.id.as_str(), name),
                        ("G1_town", "克里费尔营地")
                            | ("G2_town", "阿杜拉的商队")
                            | ("HideoutSummit", "藏身处：众神高原")
                    );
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
            Signal::Session
        } else if !debug {
            self.system(text.strip_prefix(": ")?, at, tick)?
        } else {
            return None;
        };
        Some(Event { at, tick, signal })
    }

    fn actor(&self, name: &str) -> Option<u64> {
        if name.is_empty()
            || name.chars().count() > 40
            || name.contains([' ', ':', '：', '@', '#', '<', '>'])
        {
            return None;
        }
        Some(self.actor_key.hash_one(name))
    }

    fn system(&mut self, text: &str, at: &str, tick: u64) -> Option<Signal> {
        if let Some(name) = text.strip_suffix(" 被击败了。") {
            // The separate "被 <怪物> 击败了。" line is detail, never a second death.
            let actor = self.actor(name)?;
            if self
                .defeat
                .is_some_and(|(id, t)| actor == id && tick.abs_diff(t) < 2000)
            {
                return None;
            }
            let matched = self.actor == Some(actor);
            self.defeat = Some((actor, tick));
            return Some(Signal::Down { matched });
        }
        if let Some((prefix, n)) = text.split_once("）目前等级：") {
            let (name, class) = prefix.split_once('（')?;
            let level = n.trim().parse::<u8>().ok()?;
            if !(1..=100).contains(&level) || !label(class) {
                return None;
            }
            let actor = self.actor(name)?;
            let changed = self.actor.replace(actor).is_some_and(|a| a != actor);
            return Some(Signal::Rank {
                changed,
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
        let Some(ev) = decoder.parse(s.trim_end_matches(['\r', '\n'])) else {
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
            Signal::Down { .. } => "death",
            Signal::Rank { .. } => "level",
            Signal::Fact { kind, .. } => kind,
        };
        *counts.entry(key).or_default() += 1;
    }
    counts.insert("unique_areas", zones.len() as u64);
    println!("{}", serde_json::to_string(&counts)?);
    Ok(())
}
