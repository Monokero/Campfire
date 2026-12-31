//! Read the selected sets only. Never infer actual gear from the target, use
//! cached PlayerStat values as results, or let PoB auto-convert another patch.
use super::{
    Result, candidate,
    plans::{plain, valid_level},
    xml::{self, INVALID, Node},
};
use campfire_protocol::builds::{Equipped, Summary, TREE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MISSING: &str = "请先导入对应的构筑。限时快照过期后需要重新导入。";
const VERSION: &str = "仅能预览。计算器要求 PoB2 格式 0_1 且所有天赋树为 1_0，不自动转版。";
const INCOMPLETE: &str = "仅能预览。请在 PoB2 中选定角色、天赋、装备组和主技能后重新导出。";
const EXOTIC: &str = "仅能预览。自定义词缀、队伍或未识别配置未获验证。";
const BAD_ITEMS: &str = "装备数据缺失、重复或引用无效，请核对导出的装备组。";

#[derive(Clone)]
pub struct Snapshot {
    pub xml: String,
    pub info: Summary,
    pub check: Check,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    pub level: u8,
    pub class: String,
    pub ascendancy: String,
    pub weapon_set: u8,
    pub nodes: Vec<u32>,
    pub slots: BTreeMap<String, u32>,
    pub skill_id: String,
    pub skill: String,
    pub main_group: u32,
    pub active_spec: u32,
    pub active_items: u32,
    pub active_skills: u32,
    pub active_config: u32,
    pub config: BTreeMap<String, serde_json::Value>,
}

fn uint(s: &str, max: u32) -> Result<u32> {
    if s.len() > 7 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(INVALID);
    }
    s.parse::<u32>().ok().filter(|n| *n <= max).ok_or(INVALID)
}

fn positive(s: &str, max: u32) -> Result<u32> {
    uint(s, max).and_then(|n| if n == 0 { Err(INVALID) } else { Ok(n) })
}

fn set_id(parent: &Node, id: &str) -> Result<u32> {
    if parent.value(id).is_empty() {
        return Ok(1);
    }
    positive(parent.value(id), 9999)
}

fn active<'a>(parent: &'a Node, name: &str, selection: &str) -> Result<&'a Node> {
    let target = set_id(parent, selection)?;
    let mut ids = BTreeSet::new();
    let mut active = None;
    for n in parent.children.iter().filter(|c| c.name == name) {
        let id = positive(n.value("id"), 9999)?;
        if !ids.insert(id) || ids.len() > 64 {
            return Err(INVALID);
        }
        if id == target {
            active = Some(n);
        }
    }
    if ids.is_empty() && target == 1 {
        return Ok(parent);
    }
    active.ok_or(INVALID)
}

fn label(value: &str) -> Result<String> {
    let value = value.trim();
    if !plain(value, 100) {
        return Err(INVALID);
    }
    Ok(value.into())
}

fn caption(item: &Node) -> Result<(String, String)> {
    let mut lines = item.text.lines().map(str::trim).filter(|x| !x.is_empty());
    let rarity = lines.next().ok_or(BAD_ITEMS)?;
    let first = label(lines.next().ok_or(BAD_ITEMS)?)?;
    let second = if matches!(rarity, "Rarity: RARE" | "Rarity: UNIQUE" | "Rarity: RELIC") {
        label(lines.next().ok_or(BAD_ITEMS)?)?
    } else {
        String::new()
    };
    Ok((first, second))
}

fn items(root: &Node, check: &mut Check) -> Result<(Vec<Equipped>, Vec<String>)> {
    let mut equipped = vec![];
    let mut granted = vec![];
    if root.child("Items").is_none() {
        return Ok((equipped, granted));
    }
    let list = root.required("Items")?;
    let selected = active(list, "ItemSet", "activeItemSet")?;
    check.active_items = set_id(list, "activeItemSet")?;
    let set = selected
        .attrs
        .get("weaponSet")
        .or_else(|| list.attrs.get("weaponSet"));
    check.weapon_set = set.map_or(Ok(1), |s| positive(s, 3))? as u8;
    let mut items = BTreeMap::new();
    for item in list.children.iter().filter(|e| e.name == "Item") {
        let id = positive(item.value("id"), 99999)?;
        if items.insert(id, item).is_some() || items.len() > 512 {
            return Err(BAD_ITEMS);
        }
    }
    let mut seen = BTreeSet::new();
    for entry in selected.children.iter().filter(|n| n.name == "Slot") {
        let name = label(entry.value("name"))?;
        if name.is_empty() || !seen.insert(name.clone()) || seen.len() > 128 {
            return Err(BAD_ITEMS);
        }
        let id = uint(entry.value("itemId"), 99999)?;
        if id == 0 {
            continue;
        }
        let item = items.get(&id).ok_or(BAD_ITEMS)?;
        let (title, base) = caption(item)?;
        for line in item.text.lines() {
            if let Some(grant) = line.trim().strip_prefix("Grants Skill: Level ")
                && let Some((_, skill)) = grant.split_once(' ')
            {
                granted.push(label(skill)?)
            }
        }
        check.slots.insert(name.clone(), id);
        let replaceable = candidate::supported(&name);
        equipped.push(Equipped {
            slot: name,
            name: title,
            base,
            replaceable,
        });
    }
    Ok((equipped, granted))
}

fn skill(root: &Node, check: &mut Check, granted: Vec<String>) -> Result<()> {
    if root.child("Skills").is_none() {
        return Ok(());
    }
    let skills = root.required("Skills")?;
    check.active_skills = set_id(skills, "activeSkillSet")?;
    let selected = active(skills, "SkillSet", "activeSkillSet")?;
    let groups: Vec<_> = selected
        .children
        .iter()
        .filter(|n| n.name == "Skill" && n.value("removed") != "true")
        .collect();
    if groups.len() > 96 || groups.iter().any(|g| g.children.len() > 20) {
        return Err(INVALID);
    }
    if let Some(group) = groups.get((check.main_group - 1) as usize) {
        if group.value("enabled") == "false" {
            return Ok(());
        }
        if let Some(gem) = group
            .children
            .iter()
            .find(|g| g.value("enabled") != "false")
        {
            check.skill = label(gem.value("nameSpec"))?;
            check.skill_id = label(gem.value("skillId"))?;
        }
    } else if groups.is_empty() && granted.len() == 1 && check.main_group == 1 {
        check.skill = granted[0].clone();
    }
    Ok(())
}

fn custom(root: &Node) -> bool {
    if root.name == "CustomModifierBlock" && !root.text.is_empty() {
        return true;
    }
    if root.name == "Party" && (!root.children.is_empty() || root.value("append") == "true") {
        return true;
    }
    if root.name == "Input"
        && (root.value("name").starts_with("custom") || root.value("string").len() > 256)
    {
        return true;
    }
    root.children.iter().any(custom)
}

impl Snapshot {
    pub fn parse(raw: &str, remembered: bool) -> Result<Self> {
        let root = xml::parse(&xml::decode(raw)?)?;
        let build = root.required("Build")?;
        let level = positive(build.value("level"), 100)? as u8;
        if !valid_level(level) {
            return Err(INVALID);
        }
        let tree = root.required("Tree")?;
        let index = set_id(tree, "activeSpec")?;
        let spec = tree.children.get(index as usize - 1).ok_or(INVALID)?;
        if tree.children.len() > 64 || spec.name != "Spec" {
            return Err(INVALID);
        }
        let nodes = spec
            .value("nodes")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|value| uint(value, 999999))
            .collect::<Result<Vec<_>>>()?;
        if nodes.len() > 512 || nodes.iter().collect::<BTreeSet<_>>().len() != nodes.len() {
            return Err(INVALID);
        }
        let mut check = Check {
            level,
            class: label(build.value("className"))?,
            ascendancy: label(build.value("ascendClassName"))?,
            main_group: set_id(build, "mainSocketGroup")?,
            active_spec: index,
            nodes,
            active_items: 1,
            active_skills: 1,
            active_config: 1,
            slots: BTreeMap::new(),
            config: BTreeMap::new(),
            skill: String::new(),
            skill_id: String::new(),
            weapon_set: 1,
        };
        let (equipped, granted) = items(&root, &mut check)?;
        skill(&root, &mut check, granted)?;
        if root.child("Config").is_some() {
            let config = root.required("Config")?;
            let active = active(config, "ConfigSet", "activeConfigSet")?;
            for input in active.children.iter().filter(|n| n.name == "Input") {
                let value = match (
                    input.attrs.get("boolean"),
                    input.attrs.get("number"),
                    input.attrs.get("string"),
                ) {
                    (Some(v), None, None) => {
                        serde_json::Value::from(v.parse::<bool>().map_err(|_| INVALID)?)
                    }
                    (None, Some(v), None) => {
                        serde_json::Value::from(v.parse::<f64>().map_err(|_| INVALID)?)
                    }
                    (None, None, Some(v)) => serde_json::Value::from(v.clone()),
                    _ => return Err(INVALID),
                };
                if check
                    .config
                    .insert(input.value("name").into(), value)
                    .is_some()
                {
                    return Err(INVALID);
                }
            }
            check.active_config = set_id(config, "activeConfigSet")?;
        }
        let restriction = if build.value("targetVersion") != "0_1"
            || tree.children.iter().any(|s| s.value("treeVersion") != TREE)
        {
            Some(VERSION)
        } else if custom(&root) {
            Some(EXOTIC)
        } else if check.class.is_empty()
            || check.ascendancy.is_empty()
            || check.skill.is_empty()
            || spec.value("classId").is_empty()
            || spec.value("ascendClassId").is_empty()
            || root.child("Items").is_none()
            || root.child("Skills").is_none()
        {
            Some(INCOMPLETE)
        } else {
            None
        };
        let info = Summary {
            level,
            class: check.class.clone(),
            ascendancy: check.ascendancy.clone(),
            tree: label(spec.value("treeVersion"))?,
            passives: check.nodes.len(),
            skill: check.skill.clone(),
            slots: equipped,
            restriction: restriction.map(str::to_owned),
            remembered,
            left: None,
        };
        Ok(Self {
            xml: root.canonical()?,
            info,
            check,
        })
    }

    pub fn require_ready(&self) -> Result<()> {
        if self.info.restriction.is_some() {
            return Err("该构筑目前仅供预览，请先核对版本、技能和条件。");
        }
        Ok(())
    }

    pub fn equipped(&self, slot: &str) -> Result<Node> {
        let id = self.check.slots.get(slot).ok_or(BAD_ITEMS)?.to_string();
        let root = xml::parse(&self.xml)?;
        root.required("Items")?
            .children
            .iter()
            .find(|n| n.name == "Item" && n.value("id") == id)
            .cloned()
            .ok_or(BAD_ITEMS)
    }

    /// Add a new item ID, only changing one slot in the selected set. Shared
    /// item IDs in other equipment sets or sockets keep pointing to the old item.
    pub fn swap(&self, slot: &str, raw: String, ranges: Vec<Node>) -> Result<Self> {
        if !candidate::supported(slot) || !self.check.slots.contains_key(slot) {
            return Err(BAD_ITEMS);
        }
        let mut root = xml::parse(&self.xml)?;
        let list = root
            .children
            .iter_mut()
            .find(|n| n.name == "Items")
            .ok_or(BAD_ITEMS)?;
        let used = list
            .children
            .iter()
            .filter(|n| n.name == "Item")
            .map(|n| positive(n.value("id"), 99999))
            .collect::<Result<BTreeSet<_>>>()?;
        let new = (1..=99999)
            .find(|id| !used.contains(id))
            .ok_or(BAD_ITEMS)?
            .to_string();
        let active_set = if list.child("ItemSet").is_some() {
            let target = self.check.active_items.to_string();
            list.children
                .iter_mut()
                .find(|n| n.name == "ItemSet" && n.value("id") == target)
                .ok_or(BAD_ITEMS)?
        } else {
            &mut *list
        };
        let entry = active_set
            .children
            .iter_mut()
            .find(|n| n.name == "Slot" && n.value("name") == slot)
            .ok_or(BAD_ITEMS)?;
        entry.attrs.insert("itemId".into(), new.clone());
        let item = Node {
            name: "Item".into(),
            attrs: BTreeMap::from([("id".into(), new)]),
            text: raw,
            children: ranges,
        };
        list.children.insert(0, item);
        let result = Self::parse(&root.canonical()?, false)?;
        result.require_ready()?;
        Ok(result)
    }
}
