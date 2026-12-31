//! Only explicit individual edits. No automatic inference from chat, item
//! or image contents. Anonymous profiles are transient.
use super::{Result, today};
use crate::model::write_json;
use campfire_protocol::advisor::{Count, Facts, Field, Usage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use time::Date;

const SAVE: &str = "偏好未能保存，请检查本机目录权限。";
pub fn price(value: &str) -> bool {
    value.is_empty()
        || ["神圣石", "崇高石", "混沌石"].iter().any(|suffix| {
            value.strip_suffix(suffix).is_some_and(|n| {
                n.len() <= 9
                    && n.bytes().all(|c| c.is_ascii_digit() || c == b'.')
                    && n.split_once('.').is_none_or(|(int, dec)| {
                        !int.is_empty() && !dec.is_empty() && dec.len() <= 2
                    })
                    && n.parse::<f64>().is_ok_and(|n| n > 0. && n <= 999999.)
            })
        })
}
fn valid(f: &Facts) -> bool {
    matches!(f.style.as_str(), "" | "近战" | "远程" | "法术" | "召唤")
        && matches!(f.goal.as_str(), "" | "刷图" | "首领" | "兼顾")
        && [&f.skill, &f.ascendancy, &f.weapon].iter().all(|s| {
            !super::evidence::dangerous(s)
                && s.chars().count() <= 24
                && s.chars().all(|c| c.is_alphabetic() || " ·-".contains(c))
        })
        && price(&f.budget)
}
fn put(f: &mut Facts, field: Field, value: String) {
    match field {
        Field::Style => f.style = value,
        Field::Goal => f.goal = value,
        Field::Budget => f.budget = value,
        Field::Skill => f.skill = value,
        Field::Ascendancy => f.ascendancy = value,
        Field::Weapon => f.weapon = value,
    }
}
fn file(dir: &Path, profile: &str) -> PathBuf {
    let id: String = Sha256::digest(profile.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    dir.join(format!("advisor-{id}.json"))
}

#[derive(Default)]
pub struct Memory {
    pub profile: Option<String>,
    pub saved: Facts,
    pub current: Facts,
    pub warning: bool,
}
impl Memory {
    pub fn load(dir: &Path, profile: Option<&str>) -> Self {
        let Some(id) = profile else {
            return Self::default();
        };
        let mut value = Self {
            profile: Some(id.to_owned()),
            ..Self::default()
        };
        match fs::File::open(file(dir, id)) {
            Ok(f) => match serde_json::from_reader::<_, Facts>(f.take(512)) {
                Ok(data) if valid(&data) => {
                    value.saved = data.clone();
                    value.current = data
                }
                _ => value.warning = true,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => value.warning = true,
        }
        value
    }
    pub fn erase(dir: &Path, id: &str) -> Result<()> {
        match fs::remove_file(file(dir, id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(SAVE),
        }
    }
    pub fn apply(&mut self, dir: &Path, field: Field, value: String, persist: bool) -> Result<()> {
        let mut next = self.current.clone();
        put(&mut next, field, value.clone());
        if !valid(&next) {
            return Err("只写技能或玩法名，限 24 个字。预算最多两位小数。");
        }
        if persist {
            let Some(id) = self.profile.as_deref() else {
                return Err("角色未确认，只能本话题使用。");
            };
            let mut saved = self.saved.clone();
            put(&mut saved, field, value);
            if [
                &saved.style,
                &saved.goal,
                &saved.budget,
                &saved.skill,
                &saved.ascendancy,
                &saved.weapon,
            ]
            .iter()
            .all(|v| v.is_empty())
            {
                Self::erase(dir, id)?;
            } else {
                write_json(&file(dir, id), &saved).map_err(|_| SAVE)?
            }
            self.saved = saved;
            self.warning = false;
        }
        self.current = next;
        Ok(())
    }
}

// This ledger is entirely separate from model tokens. For example a result
// filtered out for safety was still nonempty and billable at the API boundary.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    total: Count,
    days: BTreeMap<String, Count>,
}
pub struct Searches {
    data: Data,
    path: PathBuf,
    damaged: bool,
    error: bool,
}
pub enum Event {
    Paid,
    Empty,
    Failed,
    Unknown,
}
fn add(a: &mut Count, b: &Count) {
    a.paid = a.paid.saturating_add(b.paid);
    a.empty = a.empty.saturating_add(b.empty);
    a.failed = a.failed.saturating_add(b.failed);
    a.unknown = a.unknown.saturating_add(b.unknown);
}
fn dates(now: Date) -> Vec<String> {
    (0..7)
        .map(|i| (now - time::Duration::days(i)).to_string())
        .collect()
}
impl Searches {
    pub fn load(root: &Path) -> Self {
        let path = root.join("advisor-search-counts.json");
        let mut damaged = false;
        let data = match fs::File::open(&path) {
            Ok(f) => match serde_json::from_reader::<_, Data>(f.take(8192)) {
                Ok(d)
                    if d.days.len() <= 7
                        && d.days.keys().all(|key| {
                            key.len() == 10 && key.bytes().all(|b| b.is_ascii_digit() || b == b'-')
                        }) =>
                {
                    d
                }
                _ => {
                    damaged = true;
                    Data::default()
                }
            },
            Err(e) => {
                damaged = e.kind() != std::io::ErrorKind::NotFound;
                Data::default()
            }
        };
        Self {
            data,
            path,
            damaged,
            error: false,
        }
    }
    pub fn record(&mut self, event: Event) {
        self.record_at(event, today())
    }
    fn record_at(&mut self, event: Event, date: Date) {
        let mut entry = Count::default();
        match event {
            Event::Paid => entry.paid = 1,
            Event::Empty => entry.empty = 1,
            Event::Failed => entry.failed = 1,
            Event::Unknown => entry.unknown = 1,
        }
        let dates = dates(date);
        self.data.days.retain(|d, _| dates.contains(d));
        add(self.data.days.entry(dates[0].clone()).or_default(), &entry);
        add(&mut self.data.total, &entry);
        self.error = !self.damaged && write_json(&self.path, &self.data).is_err()
    }
    pub fn report(&self, date: Date) -> Usage {
        let mut result = Usage {
            total: self.data.total.clone(),
            warning: self.damaged || self.error,
            ..Usage::default()
        };
        for (idx, day) in dates(date).iter().enumerate() {
            if let Some(count) = self.data.days.get(day) {
                if idx == 0 {
                    result.today = count.clone()
                }
                add(&mut result.week, count);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_dates_and_unknown_charge() {
        let root = std::env::temp_dir().join(format!(
            "campfire-search-test-{}",
            super::super::nonce().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let now = today();
        let mut s = Searches::load(&root);
        s.record_at(Event::Paid, now - time::Duration::days(7));
        s.record_at(Event::Paid, now - time::Duration::days(6));
        s.record_at(Event::Unknown, now);
        let report = Searches::load(&root).report(now);
        assert_eq!(
            (
                report.total.paid,
                report.week.paid,
                report.today.paid,
                report.today.unknown
            ),
            (2, 1, 0, 1)
        );
        fs::remove_dir_all(root).unwrap();
    }
}
