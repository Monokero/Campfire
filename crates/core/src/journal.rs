//! Local campaign checklist. A visit is evidence of a route, never of a missing reward.
mod checklist;
mod profiles;
use campfire_protocol::{Campaign, OverlayPriorities};
pub use checklist::{ChecklistToken, MapChecklist};
pub use profiles::{Recognition, valid_name};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Atlas {
    maps: Vec<Area>,
}
#[derive(Deserialize)]
struct Area {
    ids: Vec<String>,
    name: String,
    act: u8,
    tip: String,
    rewards: Vec<Item>,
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
    atlas: Atlas,
    save: Save,
    identity: Identity,
    path: Option<PathBuf>,
    save_error: bool,
    unreadable: bool,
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
    pub fn new(json: &str) -> Self {
        Self {
            atlas: serde_json::from_str(json).expect("validated embedded atlas"),
            save: Save::default(),
            identity: Identity::default(),
            path: None,
            save_error: false,
            unreadable: false,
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
        self.path = Some(path);
    }
    fn persist(&mut self) {
        let Some(path) = &self.path else { return };
        if self.unreadable {
            return;
        }
        let temp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec(&self.save).expect("checklist is serializable");
        self.save_error = fs::write(&temp, bytes)
            .and_then(|_| fs::rename(&temp, path))
            .is_err();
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
    pub fn notify(&mut self, t: u64) -> String {
        let key = self
            .candidate(t)
            .expect("candidate rechecked on tick")
            .to_string();
        let (a, r) = self.item(&key).unwrap();
        let msg = if self.status(&key) == "pending" {
            format!(
                "你标记了「{}」的{}还没领。现在要核对一下吗？",
                a.name, r.title
            )
        } else {
            format!("刚才经过「{}」。{}", a.name, r.ask)
        };
        self.asked.insert(key.clone());
        self.manual.retain(|(k, _)| *k != key);
        self.focus = key;
        self.ambiguous = false;
        msg
    }
    pub fn snapshot(&self, t: u64) -> Campaign {
        Campaign {
            profile: self.save.profile,
            profiles: self.profiles(),
            candidates: self.candidates(),
            auto_switch: self.save.auto_switch,
            identity: self.mode().into(),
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
    pub fn clue(&mut self, key: &str, step: u8) -> Option<String> {
        let (area, r) = self.item(key)?;
        let msg = match step {
            1 => format!("{} · {}", area.name, r.ask),
            2 => r.hint.clone(),
            _ => format!("{} · {}。{}", area.name, r.value, r.answer),
        };
        self.focus = key.into();
        self.ambiguous = false;
        Some(msg)
    }
    pub fn guide(&mut self, step: u8, t: u64) -> Option<String> {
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
    fn answer_item(&mut self, key: String, q: &str) -> Option<(String, u8)> {
        let step = if q.contains("提示") || q.contains("线索") {
            1
        } else {
            3
        };
        self.clue(&key, step).map(|m| (m, step))
    }

    // Look up the actual reward, independently of overlay preferences. In
    // particular, a level alone doesn't identify one encounter across maps.
    fn gem_query(&mut self, q: &str, scope: Option<&str>, act: u8) -> Option<(String, u8)> {
        let kind = ["辅助", "技能", "精魂"]
            .into_iter()
            .find(|kind| q.contains(kind));
        let level = q.split_once('级').and_then(|(prefix, _)| {
            let digits = prefix.rsplit(|c: char| !c.is_ascii_digit()).next()?;
            if !digits.is_empty() {
                return Some(format!("{digits}级"));
            }
            let last = prefix.chars().next_back()?;
            "零一二三四五六七八九十"
                .chars()
                .position(|c| c == last)
                .map(|n| format!("{n}级"))
        });
        let matches: Vec<_> = self
            .atlas
            .maps
            .iter()
            .filter(|a| scope.is_none_or(|name| a.name == name) && (act == 0 || a.act == act))
            .flat_map(|a| a.rewards.iter().map(move |r| (a, r)))
            .filter(|(_, r)| {
                r.category == "宝石"
                    && level.as_ref().is_none_or(|s| r.value.starts_with(s))
                    && kind.is_none_or(|s| r.value.contains(s))
            })
            .collect();
        if let [(_, item)] = matches.as_slice() {
            return self.answer_item(item.key.clone(), q);
        }
        let reply = Self::describe_matches(&matches);
        self.focus.clear();
        self.ambiguous = true;
        Some((reply, 0))
    }

    fn describe_matches(matches: &[(&Area, &Item)]) -> String {
        if matches.is_empty() {
            return "清单里还没查到符合条件的宝石记录。可以告诉我具体的地图或事件名。".to_owned();
        }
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
    pub fn query(&mut self, s: &str, t: u64) -> Option<(String, u8)> {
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
        let area = self
            .atlas
            .maps
            .iter()
            .filter(|a| q.contains(&a.name))
            .max_by_key(|a| a.name.len());
        let direct: Vec<_> = self
            .atlas
            .maps
            .iter()
            .filter(|a| area.is_none_or(|named| named.name == a.name))
            .flat_map(|a| a.rewards.iter().map(move |r| (a, r)))
            .filter(|(_, r)| q.contains(&r.title))
            .collect();
        match direct.as_slice() {
            [] => {}
            [(_, r)] => return self.answer_item(r.key.clone(), q),
            _ => {
                let reply = Self::describe_matches(&direct);
                self.focus.clear();
                self.ambiguous = true;
                return Some((reply, 0));
            }
        }
        let act = if q.contains("第一章") || q.contains("第1章") {
            1
        } else if q.contains("第二章") || q.contains("第2章") {
            2
        } else {
            0
        };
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
                .find(|a| act == 0 && a.name == self.area && !a.ids[0].ends_with("_town"));
            let scope = area.or(current).map(|a| a.name.clone());
            return self.gem_query(q, scope.as_deref(), act);
        }
        if act != 0 && area.is_none() && (general || q.contains("奖励") || q.contains("天赋")) {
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
            return Some((
                format!(
                    "第 {act} 章可核对{}项。{}。进度以你的勾选为准。",
                    names.len(),
                    names.join("，")
                ),
                0,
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
                .or_else(|| current.filter(|a| !a.ids[0].ends_with("_town")))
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
            let msg = if summary.is_empty() && priority.is_some() {
                format!("「{}」暂无这类奖励记录。", a.name)
            } else if summary.is_empty() {
                format!("「{}」暂无独立奖励记录。{}", a.name, a.tip)
            } else if priority.is_some() {
                format!("「{}」可以核对{}。", a.name, summary.join("、"))
            } else {
                format!("「{}」可以核对{}。{}", a.name, summary.join("、"), a.tip)
            };
            self.focus = focus.map_or(String::new(), |r| r.key.clone());
            self.ambiguous = ambiguous;
            return Some((msg, if self.focus.is_empty() { 0 } else { 1 }));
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
        Some((reply, if count == 0 { 0 } else { 1 }))
    }
}

#[cfg(test)]
mod tests;
