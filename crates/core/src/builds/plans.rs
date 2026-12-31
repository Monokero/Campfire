//! A manual route is an explicit player choice. A PoB snapshot or a map level
//! never advances it or changes the currently worn equipment.
use super::{Result, new_id};
use campfire_protocol::{
    builds::{Plan, Source},
    credential::looks_like_key,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const INVALID: &str = "请检查路线的名称、阶段、目标、等级和长度。";
const OLD: &str = "这份路线已切换或删除，请重新选择。";
const LIMIT: usize = 8;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    pub plans: Vec<Plan>,
    pub active: Option<String>,
    pub manual_level: Option<u8>,
    /// Only populated upon an explicit, per-import local-save choice.
    pub current: Option<String>,
    pub target: Option<String>,
}

pub fn valid_level(n: u8) -> bool {
    (1..=100).contains(&n)
}

pub fn plain(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !looks_like_key(text)
        && !text.chars().any(|c| c.is_control() || matches!(c,
           '<'|'>'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
}

fn clean(s: &mut String, limit: usize) -> Result<()> {
    *s = s.trim().into();
    if !plain(s, limit) {
        return Err(INVALID);
    }
    Ok(())
}

fn validate(plan: &mut Plan) -> Result<()> {
    clean(&mut plan.title, 40)?;
    clean(&mut plan.skill, 48)?;
    clean(&mut plan.budget, 32)?;
    clean(&mut plan.link, 480)?;
    plan.notes = plan.notes.replace("\r\n", "\n").trim().into();
    if plan.title.is_empty()
        || !plain(&plan.notes.replace('\n', " "), 480)
        || !(1..=6).contains(&plan.stages.len())
        || plan.done > plan.stages.len()
        || plan
            .id
            .as_ref()
            .is_some_and(|id| id.len() != 24 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(INVALID);
    }
    if !plan.link.is_empty() {
        let Some(url) = plan.link.strip_prefix("https://") else {
            return Err("攻略链接请用 https:// 开头。");
        };
        let host = url.split(['/', '?', '#']).next().unwrap_or("");
        if !host.contains('.')
            || host.split('.').any(|part| {
                part.is_empty() || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            || url.contains(['@', '\\'])
            || url.chars().any(char::is_whitespace)
        {
            return Err("链接只作本地备忘，请去掉账号、空格或多余字符。");
        }
    }
    for stage in &mut plan.stages {
        clean(&mut stage.phase, 24)?;
        clean(&mut stage.node, 28)?;
        clean(&mut stage.condition, 90)?;
        clean(&mut stage.upgrade, 110)?;
        if stage.level.is_some_and(|n| !valid_level(n)) || stage.attributes.len() > 3 {
            return Err(INVALID);
        }
        for attr in &mut stage.attributes {
            clean(attr, 12)?;
        }
        stage.attributes.retain(|v| !v.is_empty());
        if stage.attributes.iter().collect::<BTreeSet<_>>().len() != stage.attributes.len() {
            return Err("同一阶段的目标属性请勿重复。");
        }
        if stage.node.is_empty() && stage.attributes.is_empty() && stage.upgrade.is_empty() {
            return Err("每个阶段至少写一个大点、目标属性或换装步骤。");
        }
    }
    Ok(())
}

fn short(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        return s.to_string();
    }
    let prefix = s.chars().take(limit.saturating_sub(1)).collect::<String>();
    format!("{prefix}…")
}

impl Book {
    pub fn check(&mut self) -> Result<()> {
        let mut seen = BTreeSet::new();
        if self.plans.len() > LIMIT || self.manual_level.is_some_and(|n| !valid_level(n)) {
            return Err(INVALID);
        }
        for plan in &mut self.plans {
            validate(plan)?;
            if !seen.insert(plan.id.clone().ok_or(INVALID)?) {
                return Err(INVALID);
            }
        }
        if self.active.as_ref().is_some_and(|id| !seen.contains(id)) {
            return Err(OLD);
        }
        Ok(())
    }

    pub fn save(&mut self, mut plan: Plan) -> Result<()> {
        validate(&mut plan)?;
        if let Some(id) = plan.id.as_deref() {
            let original = self
                .plans
                .iter_mut()
                .find(|p| p.id.as_deref() == Some(id))
                .ok_or(OLD)?;
            self.active = plan.id.clone();
            *original = plan;
        } else {
            if self.plans.len() >= LIMIT {
                return Err("每个角色最多保留 8 份路线，请先移除不用的路线。");
            }
            plan.id = Some(new_id()?);
            self.active = plan.id.clone();
            self.plans.push(plan);
        }
        Ok(())
    }

    pub fn select(&mut self, id: Option<String>) -> Result<()> {
        if id.is_some() && !self.plans.iter().any(|p| p.id == id) {
            return Err(OLD);
        }
        self.active = id;
        Ok(())
    }

    pub fn progress(&mut self, id: String, done: usize) -> Result<()> {
        if self.active.as_ref() != Some(&id) {
            return Err(OLD);
        }
        let p = self
            .plans
            .iter_mut()
            .find(|p| p.id.as_ref() == Some(&id))
            .ok_or(OLD)?;
        if done > p.stages.len() {
            return Err(INVALID);
        }
        p.done = done;
        Ok(())
    }

    pub fn delete(&mut self, id: String) -> Result<()> {
        let index = self
            .plans
            .iter()
            .position(|p| p.id.as_ref() == Some(&id))
            .ok_or(OLD)?;
        if self.active.as_ref() == Some(&id) {
            self.active = None;
        }
        self.plans.remove(index);
        Ok(())
    }

    pub fn snapshot(&mut self, side: Source) -> &mut Option<String> {
        match side {
            Source::Target => &mut self.target,
            Source::Current => &mut self.current,
        }
    }

    fn stage(&self) -> Option<&campfire_protocol::builds::Stage> {
        let active = self.active.as_ref()?;
        let plan = self.plans.iter().find(|p| p.id.as_ref() == Some(active))?;
        plan.stages.get(plan.done)
    }

    pub fn attributes(&self) -> Option<String> {
        let values = &self.stage()?.attributes;
        if values.is_empty() {
            return None;
        }
        Some(format!(
            "阶段目标 · 共 {} 项\n{}",
            values.len(),
            values.join(" · ")
        ))
    }

    /// Two rows, preserving each target value in full. Only the manual action
    /// label can be shortened. Neither levels nor imports advance a route.
    pub fn next(&self, verified_level: Option<u8>) -> Option<String> {
        let s = self.stage()?;
        let level = self.manual_level.or(verified_level);
        let target = match (level, s.level) {
            (None, Some(n)) => format!("等级待核 · 目标 {n} 级"),
            (Some(a), Some(b)) if a < b => format!("现 {a} 级 · 目标 {b} 级"),
            _ => String::new(),
        };
        let step = if !s.node.is_empty() {
            if s.condition.is_empty() {
                format!("大点 {}", s.node)
            } else {
                format!("核对前置后追 {}", s.node)
            }
        } else if !s.upgrade.is_empty() {
            format!("换装 {}", s.upgrade)
        } else {
            String::new()
        };
        let header = [target, step]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let attrs = if s.attributes.is_empty() {
            String::new()
        } else {
            format!("目标 {}", s.attributes.join(" · "))
        };
        let limit = 79 - attrs.chars().count();
        let lines = [short(&header, limit), attrs]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}
