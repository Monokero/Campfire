//! Local campaign checklist. A visit is evidence of a route, never of a missing reward.
mod checklist;
mod profiles;
use campfire_protocol::{Campaign, OverlayPriorities};
pub use checklist::{ChecklistToken, MapChecklist};
pub use profiles::{Recognition, Resume, valid_name};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
pub struct Atlas {
    chapters: Vec<Chapter>,
    maps: Vec<Area>,
}
#[derive(Deserialize)]
struct Chapter {
    act: u8,
    label: String,
}
#[derive(Deserialize)]
struct Area {
    ids: Vec<String>,
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    quiet: bool,
    kind: String,
    act: u8,
    tip: String,
    rewards: Vec<Item>,
}

impl Area {
    fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.aliases.iter().map(String::as_str))
    }

    fn quiet(&self) -> bool {
        self.quiet && self.kind != "城镇" && self.rewards.is_empty()
    }
}

impl Atlas {
    #[cfg(windows)]
    pub fn battlefield(&self, name: &str) -> bool {
        self.maps.iter().any(|a| a.kind == "赛季" && a.name == name)
    }

    /// Both parts of the generation/loading pair must be in the curated atlas.
    /// Never fall back to loose text matching for a live game event.
    pub fn lookup(&self, id: &str, name: &str) -> Option<(&str, bool)> {
        self.maps
            .iter()
            .find(|a| a.ids.iter().any(|known| known == id) && a.names().any(|n| n == name))
            .map(|a| (a.name.as_str(), a.kind == "城镇"))
    }
    #[cfg(all(windows, test))]
    pub fn max_rows(&self) -> usize {
        self.maps.iter().map(|a| a.rewards.len()).max().unwrap()
    }
}
#[derive(Deserialize)]
struct Item {
    key: String,
    check: String,
    priority: Priority,
    #[serde(rename = "overlayIds")]
    overlay_ids: Option<Vec<String>>,
    #[serde(default)]
    linked: Vec<String>,
    title: String,
    value: String,
    ask: String,
    hint: String,
    answer: String,
    #[serde(rename = "type")]
    category: String,
}

/// Only curated text, built where an actual coaching line is produced. No
/// checklist state, user notes or log strings are part of this projection.
pub struct CoachLine {
    pub title: String,
    pub text: String,
    pub facts: String,
}
impl CoachLine {
    pub fn template(title: &'static str, text: &'static str) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            facts: String::new(),
        }
    }
    fn reward(a: &Area, r: &Item, text: String) -> Self {
        Self {
            title: format!("{} · {}", a.name, r.title),
            text,
            facts: format!("{}。{}。{}", r.check, r.value, r.answer),
        }
    }
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    #[serde(rename = "必拿")]
    Permanent,
    #[serde(rename = "推荐")]
    Recommended,
    #[serde(rename = "可选")]
    Optional,
    #[serde(rename = "探索")]
    Exploration,
}

impl Priority {
    fn visible(self, settings: OverlayPriorities) -> bool {
        match self {
            Self::Permanent => true,
            Self::Recommended => settings.recommended,
            Self::Optional => settings.optional,
            Self::Exploration => settings.exploration,
        }
    }
}

use profiles::{Identity, Save};

pub struct Journal {
    atlas: &'static Atlas,
    save: Save,
    identity: Identity,
    path: Option<PathBuf>,
    save_error: bool,
    unreadable: bool,
    cleanup_after: u64,
    visited: Vec<String>,
    area: String,
    pub focus: String,
    pub ambiguous: bool,
    // Only live visits or an explicit action can create candidates. No persisted timers.
    visits: Vec<(usize, u64)>,
    manual: Vec<(String, u64)>,
    asked: HashSet<String>,
    checklist: checklist::ActiveRows,
}
impl Journal {
    pub fn new(atlas: &'static Atlas) -> Self {
        Self {
            atlas,
            save: Save::default(),
            identity: Identity::default(),
            path: None,
            save_error: false,
            unreadable: false,
            cleanup_after: 0,
            visited: vec![],
            area: String::new(),
            focus: String::new(),
            ambiguous: false,
            visits: vec![],
            manual: vec![],
            asked: HashSet::new(),
            checklist: checklist::ActiveRows::default(),
        }
    }
    /// A legacy version cannot represent additional slots and names. Never
    /// overwrite either legacy file, even if a newer one is corrupt.
    pub fn attach_profiles(&mut self, dir: &Path) {
        let path = dir.join("poe2-progress-v3.json");
        for version in [3, 2, 1] {
            match fs::read(dir.join(format!("poe2-progress-v{version}.json"))) {
                Ok(bytes) => {
                    if let Ok(save) = serde_json::from_slice::<Save>(&bytes)
                        && save.valid(version)
                        && save.slots.iter().all(|s| {
                            s.iter().all(|(k, v)| {
                                self.item(k).is_some()
                                    && matches!(v.as_str(), "pending" | "done" | "skipped")
                            })
                        })
                    {
                        self.save = save;
                    } else {
                        self.unreadable = true;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => self.unreadable = true,
            }
            break;
        }
        self.save_error = self.unreadable;
        // A stale workbench must not approve an operation in a new daemon.
        self.identity.revision = getrandom::u32().unwrap_or_default() & 0x7fff_ffff;
        self.path = Some(path);
    }
    fn persist(&mut self) {
        if self.unreadable {
            return;
        }
        if self.path.is_some() {
            self.ensure_tool_key();
        }
        self.save_error = self.save_to_disk().is_err();
    }
    fn save_to_disk(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let temp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec(&self.save).expect("checklist is serializable");
        fs::write(&temp, bytes)?;
        fs::rename(&temp, path)
    }
    pub fn cleanup_pending(&self) -> bool {
        !self.save.retired_keys.is_empty()
    }
    /// Only a successful save can retire an owner. Removal and acknowledgement
    /// must both be repeatable after a crash, a locked file or a full disk.
    #[cfg(any(windows, test))]
    pub fn sweep_retired(&mut self, now: u64, mut forget: impl FnMut(&str) -> bool) {
        if !self.cleanup_pending()
            || now < self.cleanup_after
            || self.save_error
            || self.unreadable
            || self.path.is_none()
        {
            return;
        }
        self.cleanup_after = now.saturating_add(5000);
        let pending = self.save.retired_keys.clone();
        self.save.retired_keys.retain(|id| !forget(id));
        if pending.len() != self.save.retired_keys.len() && self.save_to_disk().is_err() {
            self.save.retired_keys = pending;
        }
    }
    fn marks(&self) -> &BTreeMap<String, String> {
        &self.save.slots[(self.save.profile - 1) as usize]
    }
    fn item(&self, key: &str) -> Option<(&Area, &Item)> {
        self.atlas
            .maps
            .iter()
            .find_map(|a| a.rewards.iter().find(|r| r.key == key).map(|r| (a, r)))
    }
    fn status(&self, key: &str) -> &str {
        self.marks().get(key).map_or("unsure", String::as_str)
    }
    #[cfg(windows)]
    pub fn active_profile(&self) -> u16 {
        self.save.profile
    }
    pub fn clear_route(&mut self) {
        self.ambiguous = false;
        self.visits.clear();
        self.depart();
        self.focus.clear();
    }
    pub fn depart(&mut self) {
        self.area.clear();
        self.invalidate_checklist();
    }
    /// Only a known atlas name may enter a cloud prompt. Never use log text.
    pub fn verified_area(&self) -> Option<&str> {
        self.atlas
            .maps
            .iter()
            .find(|a| a.name == self.area)
            .map(|a| a.name.as_str())
    }
    #[cfg(windows)]
    pub fn route_notice(&self) -> Option<(&'static str, &'static str)> {
        self.atlas
            .maps
            .iter()
            .find(|a| a.name == self.area && a.kind != "城镇" && a.rewards.is_empty())
            .map(|a| {
                (
                    a.name.as_str(),
                    if a.quiet() {
                        "这张图暂无特别需要留意的内容"
                    } else {
                        "本图暂无单列待办"
                    },
                )
            })
    }
    pub fn reset(&mut self) {
        self.clear_route();
        self.visited.clear();
        self.manual.clear();
        self.asked.clear();
    }
    pub fn auto(&mut self, on: bool) {
        if self.save.auto_check == on && !self.save_error {
            return;
        }
        self.save.auto_check = on;
        if !on {
            self.visits.clear()
        }
        self.persist()
    }
    pub fn visit(&mut self, id: &str, name: &str, safe: bool, live: bool, t: u64) {
        self.depart();
        let Some(i) = self
            .atlas
            .maps
            .iter()
            .position(|a| a.name == name && a.ids.iter().any(|s| s == id))
        else {
            if !safe {
                self.clear_route()
            }
            return;
        };
        let zone = &self.atlas.maps[i];
        self.area.clone_from(&zone.name);
        if !live || self.locked() {
            return;
        }
        if !self.visited.contains(&zone.name) {
            self.visited.push(zone.name.clone())
        }
        if safe {
            return;
        }
        self.checklist.enter(id, &zone.rewards);
        self.ambiguous = false;
        self.focus.clear();
        self.visits
            .retain(|(j, _)| *j != i && self.atlas.maps[*j].act == zone.act);
        if self.save.auto_check && zone.rewards.iter().any(|r| r.category == "永久") {
            self.visits.push((i, t))
        }
    }
    /// Rehydrate controls only. Do not create route visits, pending reminders,
    /// changes to progress, or a new journal entry.
    pub fn restore_rows(&mut self, id: &str, name: &str) -> bool {
        let Some(area) = self
            .atlas
            .maps
            .iter()
            .find(|a| a.kind != "城镇" && a.name == name && a.ids.iter().any(|s| s == id))
        else {
            return false;
        };
        self.area.clone_from(&area.name);
        self.invalidate_checklist();
        if !self.locked() {
            self.checklist.enter(id, &area.rewards);
        }
        true
    }
    pub fn mark(&mut self, key: &str, status: &str, t: u64) -> Option<String> {
        if self.locked() {
            return None;
        }
        let (area, r) = self.item(key)?;
        let what = match status {
            "unsure" => "待核对",
            "pending" => "还没领",
            "done" => "已完成",
            "skipped" => "已跳过",
            _ => return None,
        };
        let label = format!("{} · {} · {what}", area.name, r.title);
        self.checklist.edited(key);
        self.store_mark(key, status, (status == "pending").then_some(t));
        self.focus = key.into();
        self.ambiguous = false;
        Some(label)
    }
    // Both interfaces share the saved slots. Undo restores the original
    // deadline of an explicit reminder, never creates a new one.
    fn store_mark(&mut self, key: &str, status: &str, pending_at: Option<u64>) {
        let changed = self.status(key) != status;
        self.manual.retain(|(k, _)| k != key);
        let marks = &mut self.save.slots[(self.save.profile - 1) as usize];
        if status == "unsure" {
            marks.remove(key);
        } else {
            marks.insert(key.into(), status.into());
        }
        if let Some(at) = pending_at {
            let pos = self.manual.partition_point(|(_, time)| *time <= at);
            self.manual.insert(pos, (key.to_owned(), at));
        }
        if changed || self.save_error {
            self.persist();
        }
    }
    // Prioritise a player's explicit request, then the most recent live permanent reward.
    pub fn candidate(&self, t: u64) -> Option<&str> {
        if let Some((key, _)) = self
            .manual
            .iter()
            .rev()
            .find(|(_, at)| t.saturating_sub(*at) < 600_000)
        {
            return Some(key);
        }
        if !self.save.auto_check {
            return None;
        }
        self.visits
            .iter()
            .rev()
            .filter(|(_, at)| t.saturating_sub(*at) < 1_800_000)
            .flat_map(|(i, _)| &self.atlas.maps[*i].rewards)
            .find(|r| {
                r.category == "永久"
                    && !self.asked.contains(&r.key)
                    && matches!(self.status(&r.key), "unsure" | "pending")
            })
            .map(|r| r.key.as_str())
    }
    pub fn notify(&mut self, t: u64) -> (String, Option<CoachLine>) {
        let key = self
            .candidate(t)
            .expect("candidate rechecked on tick")
            .to_string();
        let (a, r) = self.item(&key).unwrap();
        let manual = self.status(&key) == "pending";
        let msg = if manual {
            format!(
                "你标记了「{}」的{}还没领。现在要核对一下吗？",
                a.name, r.title
            )
        } else {
            format!("刚才经过「{}」。{}", a.name, r.ask)
        };
        let public = (!manual).then(|| CoachLine::reward(a, r, msg.clone()));
        self.asked.insert(key.clone());
        self.manual.retain(|(k, _)| *k != key);
        self.focus = key;
        self.ambiguous = false;
        (msg, public)
    }
    pub fn snapshot(&self, t: u64) -> Campaign {
        Campaign {
            profile: self.save.profile,
            profiles: self.profiles(),
            candidates: self.candidates(),
            auto_switch: self.save.auto_switch,
            identity: self.mode().into(),
            identity_source: self.identity.source.into(),
            can_delete: !self.unreadable,
            delete_error: self.identity.delete_error,
            tools_ready: self.tool_profile().is_some(),
            cleanup_pending: self.cleanup_pending(),
            explicit_creation: self.save.explicit_creation,
            revision: self.revision(),
            locked: self.locked(),
            auto_check: self.save.auto_check,
            save_error: self.save_error,
            marks: self.marks().clone(),
            visited: self.visited.clone(),
            area: self.area.clone(),
            focus: self.focus.clone(),
            next: self.candidate(t).unwrap_or_default().to_owned(),
        }
    }

    fn line(&self, key: &str, step: u8) -> Option<CoachLine> {
        let (area, r) = self.item(key)?;
        let msg = match step {
            1 => format!("{} · {}", area.name, r.ask),
            2 => r.hint.clone(),
            _ => format!("{} · {}。{}", area.name, r.value, r.answer),
        };
        Some(CoachLine::reward(area, r, msg))
    }
    pub fn clue(&mut self, key: &str, step: u8) -> Option<CoachLine> {
        let msg = self.line(key, step)?;
        self.focus = key.into();
        self.ambiguous = false;
        Some(msg)
    }
    pub fn guide(&mut self, step: u8, t: u64) -> Option<CoachLine> {
        let key = if !self.focus.is_empty() {
            self.focus.clone()
        } else if let Some(k) = self.candidate(t) {
            k.to_owned()
        } else {
            self.atlas
                .maps
                .iter()
                .find(|a| a.name == self.area)?
                .rewards
                .iter()
                .find(|r| !matches!(self.status(&r.key), "done" | "skipped"))?
                .key
                .clone()
        };
        self.clue(&key, step)
    }
    fn answer_item(&mut self, key: String, q: &str) -> Option<(String, u8, Option<CoachLine>)> {
        let step = if q.contains("提示") || q.contains("线索") {
            1
        } else {
            3
        };
        self.clue(&key, step)
            .map(|m| (m.text.clone(), step, Some(m)))
    }

    // Look up the actual reward, independently of overlay preferences. In
    // particular, a level alone doesn't identify one encounter across maps.
    fn reward_query(
        &mut self,
        q: &str,
        scope: Option<&str>,
        act: u8,
        currency: Option<&str>,
    ) -> Option<(String, u8, Option<CoachLine>)> {
        let kind = ["辅助", "技能", "精魂"]
            .into_iter()
            .find(|kind| q.contains(kind));
        let level = q.split_once('级').and_then(|(prefix, _)| {
            let digits = prefix.rsplit(|c: char| !c.is_ascii_digit()).next()?;
            if !digits.is_empty() {
                return Some(format!("{digits}级"));
            }
            let digit = |ch| "零一二三四五六七八九十".chars().position(|c| c == ch);
            let mut chars = prefix.chars().rev();
            let last = digit(chars.next()?)?;
            let n = match (last, chars.next()) {
                (10, Some('二')) => 20,
                (_, Some('十')) => 10 + last,
                _ => last,
            };
            Some(format!("{n}级"))
        });
        let matches: Vec<_> = self
            .atlas
            .maps
            .iter()
            .filter(|a| scope.is_none_or(|name| a.name == name) && (act == 0 || a.act == act))
            .flat_map(|a| a.rewards.iter().map(move |r| (a, r)))
            .filter(|(_, r)| {
                if let Some(term) = currency {
                    // A quest can pay a gem and a currency in a single bundle.
                    return [&r.title, &r.check, &r.value]
                        .iter()
                        .any(|text| text.contains(term));
                }
                r.category == "宝石"
                    && level.as_ref().is_none_or(|s| r.value.starts_with(s))
                    && kind.is_none_or(|s| r.value.contains(s))
            })
            .collect();
        if let [(_, item)] = matches.as_slice() {
            return self.answer_item(item.key.clone(), q);
        }
        let reply = if matches.is_empty() {
            format!(
                "清单里还没查到符合条件的{}记录。可以告诉我具体的地图或事件名。",
                currency.unwrap_or("宝石")
            )
        } else {
            Self::describe_matches(&matches)
        };
        self.focus.clear();
        self.ambiguous = true;
        Some((reply, 0, None))
    }

    fn describe_matches(matches: &[(&Area, &Item)]) -> String {
        let list = matches
            .iter()
            .take(6)
            .map(|(a, r)| format!("{}·{}（{}）", a.name, r.title, r.value))
            .collect::<Vec<_>>();
        format!(
            "有{}处符合条件。{}。想先查哪一处？",
            matches.len(),
            list.join("、")
        )
    }
    pub fn query(&mut self, s: &str, t: u64) -> Option<(String, u8, Option<CoachLine>)> {
        let compact = s.replace(char::is_whitespace, "");
        let q = compact.trim_end_matches(['？', '?', '。', '！']);
        let general = [
            "遗漏",
            "漏了",
            "漏掉",
            "永久奖励",
            "有什么奖励",
            "有啥奖励",
            "漏拿",
            "这张图",
            "这个地图",
            "这张地图",
            "地图奖励",
            "易漏",
            "永久加成",
            "永久属性",
        ]
        .iter()
        .any(|w| q.contains(w));
        let act = self
            .atlas
            .chapters
            .iter()
            .find(|ch| q.contains(&ch.label) || q.contains(&format!("第{}章", ch.act)))
            .map_or(0, |ch| ch.act);
        let area = self
            .atlas
            .maps
            .iter()
            .filter(|a| act == 0 || a.act == act)
            .flat_map(|a| {
                a.names()
                    .filter(|name| q.contains(name))
                    .map(move |name| (name.len(), a))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, a)| a);
        let mut direct: Vec<_> = self
            .atlas
            .maps
            .iter()
            .filter(|a| act == 0 || a.act == act)
            .flat_map(|a| a.rewards.iter().map(move |r| (a, r)))
            .filter(|(a, r)| {
                q.contains(&r.title)
                    && area
                        .is_none_or(|named| named.name == a.name || r.title.contains(&named.name))
            })
            .collect();
        // An encounter's name may include a shorter encounter or map name.
        // Prefer the full event unless both are mentioned separately.
        let titles: Vec<_> = direct.iter().map(|(_, r)| r.title.as_str()).collect();
        direct.retain(|(_, r)| {
            !titles.iter().any(|long| {
                long.len() > r.title.len()
                    && long.contains(&r.title)
                    && !q.replace(long, "").contains(&r.title)
            })
        });
        match direct.as_slice() {
            [] => {}
            [(_, r)] => return self.answer_item(r.key.clone(), q),
            _ => {
                let reply = Self::describe_matches(&direct);
                self.focus.clear();
                self.ambiguous = true;
                return Some((reply, 0, None));
            }
        }
        // Skill sockets and equipment sockets use different currencies. A
        // Gemcutter's Prism is a currency, never an uncut skill gem.
        let currency = [
            ("巧匠石", "巧匠石"),
            ("装备打孔", "巧匠石"),
            ("装备加孔", "巧匠石"),
            ("装备增嵌", "巧匠石"),
            ("宝石匠的棱镜", "宝石匠的棱镜"),
            ("宝石匠棱镜", "宝石匠的棱镜"),
            ("宝石棱镜", "宝石匠的棱镜"),
            ("完美工匠石", "完美工匠石"),
            ("高等工匠石", "高等工匠石"),
            ("低等工匠石", "低等工匠石"),
            ("工匠石", "工匠石"),
            ("技能加孔", "工匠石"),
            ("打孔", "工匠石"),
        ]
        .into_iter()
        .find_map(|(text, term)| q.contains(text).then_some(term));
        if let Some(term) = currency {
            let current = (q.contains("这张") || q.contains("这里") || q.contains("本图"))
                .then(|| self.area.clone());
            let scope = area.map(|a| a.name.clone()).or(current);
            return self.reward_query(q, scope.as_deref(), act, Some(term));
        }
        if ["宝石", "辅助石", "技能石"].iter().any(|s| q.contains(s))
            && (area.is_some()
                || act != 0
                || general
                || [
                    "哪里",
                    "在哪",
                    "哪拿",
                    "怎么领",
                    "怎么拿",
                    "几级",
                    "有什么",
                    "有啥",
                ]
                .iter()
                .any(|s| q.contains(s))
                || (!self.area.is_empty() && q.contains('级') && q.ends_with("宝石")))
        {
            let current = self
                .atlas
                .maps
                .iter()
                .find(|a| act == 0 && a.name == self.area && a.kind != "城镇");
            let scope = area.or(current).map(|a| a.name.clone());
            return self.reward_query(q, scope.as_deref(), act, None);
        }
        if act != 0
            && area.is_none()
            && (general
                || q.contains("奖励")
                || q.contains("天赋")
                || q.contains("必拿")
                || q.contains("永久"))
        {
            let names = self
                .atlas
                .maps
                .iter()
                .filter(|a| a.act == act)
                .flat_map(|a| {
                    a.rewards
                        .iter()
                        .filter(|r| r.category == "永久")
                        .map(move |r| format!("{}·{}", a.name, r.value))
                })
                .collect::<Vec<_>>();
            self.focus.clear();
            self.ambiguous = true;
            if names.is_empty() {
                return Some((
                    format!("第 {act} 章暂无已收录的永久奖励。可查看地图清单中的其他目标。"),
                    0,
                    None,
                ));
            }
            return Some((
                format!(
                    "第 {act} 章永久奖励可核对{}项。{}。进度以你的勾选为准。",
                    names.len(),
                    names.join("，")
                ),
                0,
                None,
            ));
        }
        if area.is_none() && !general {
            return None;
        }
        let area = area.or_else(|| {
            let current = self.atlas.maps.iter().find(|a| a.name == self.area);
            if q.contains("这张") || q.contains("这个地图") {
                return current;
            }
            self.candidate(t)
                .and_then(|k| self.item(k))
                .map(|(a, _)| a)
                .or_else(|| current.filter(|a| a.kind != "城镇"))
        });
        if let Some(a) = area {
            let priority = if q.contains("永久") || q.contains("必拿") {
                Some(Priority::Permanent)
            } else if q.contains("推荐") {
                Some(Priority::Recommended)
            } else if q.contains("可选") {
                Some(Priority::Optional)
            } else if q.contains("探索") {
                Some(Priority::Exploration)
            } else {
                None
            };
            let items: Vec<_> = a
                .rewards
                .iter()
                .filter(|r| priority.is_none_or(|p| r.priority == p))
                .collect();
            let ambiguous = items.len() != 1;
            let focus = items
                .iter()
                .find(|r| !matches!(self.status(&r.key), "done" | "skipped"));
            let summary = items
                .iter()
                .map(|r| {
                    let status = match self.status(&r.key) {
                        "pending" => "还没领",
                        "done" => "已完成",
                        "skipped" => "已跳过",
                        _ => "待核对",
                    };
                    format!("{}（{}，{status}）", r.title, r.value)
                })
                .collect::<Vec<_>>();
            let msg = if a.quiet() {
                format!("「{}」暂无特别需要留意的内容。{}", a.name, a.tip)
            } else if summary.is_empty() && priority.is_some() {
                format!("「{}」暂无这类奖励记录。", a.name)
            } else if summary.is_empty() {
                format!("「{}」暂无独立奖励记录。{}", a.name, a.tip)
            } else if priority.is_some() {
                format!("「{}」可以核对{}。", a.name, summary.join("、"))
            } else {
                format!("「{}」可以核对{}。{}", a.name, summary.join("、"), a.tip)
            };
            // The visible summary includes personal progress. Rebuild only
            // the public map facts, never copy that summary into a prompt.
            let facts = items
                .iter()
                .take(3)
                .map(|r| format!("{}：{}", r.title, r.value))
                .collect::<Vec<_>>()
                .join("。");
            let public = CoachLine {
                title: a.name.clone(),
                text: format!("「{}」{}", a.name, a.tip),
                facts,
            };
            self.focus = focus.map_or(String::new(), |r| r.key.clone());
            self.ambiguous = ambiguous;
            return Some((msg, if self.focus.is_empty() { 0 } else { 1 }, Some(public)));
        }
        let open = self
            .atlas
            .maps
            .iter()
            .filter(|a| self.visited.contains(&a.name))
            .flat_map(|a| &a.rewards)
            .filter(|r| r.category == "永久" && matches!(self.status(&r.key), "unsure" | "pending"))
            .collect::<Vec<_>>();
        let reply = if open.is_empty() {
            "本局还没有能确认的遗漏。可以打开地图清单，或告诉我想查哪张图。".into()
        } else {
            format!(
                "本局到过的区域还有这些待核对项。{}。日志无法确认是否已经领取。",
                open.iter()
                    .map(|r| r.title.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            )
        };
        let count = open.len();
        self.focus = open.first().map_or(String::new(), |r| r.key.clone());
        self.ambiguous = count > 1;
        Some((reply, if count == 0 { 0 } else { 1 }, None))
    }
}

#[cfg(test)]
mod tests;
