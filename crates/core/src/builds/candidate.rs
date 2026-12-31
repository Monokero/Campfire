//! Deliberately small, lossless grammar for candidate rare gear. Each line
//! has to match exactly, including the implicit. No "best effort" dropping of
//! unsupported modifiers, roll ranges, quality, requirements or special bases.
use super::{
    Result,
    import::{MISSING, Snapshot},
    plans::plain,
};
use campfire_protocol::builds::Candidate;

const BAD: &str =
    "仅支持带完整基底和固定数值的稀有戒指。请粘贴普通物品文本，保留物品等级与固有词缀。";
const MOD: &str = "存在不支持的词缀、品质、等级条件或数值范围，已停止试算。";
const SLOT: &str = "请先在基线中装备对应的戒指或防具，再明确选择一个替换部位。";
const DEFENCE: &str =
    "防具需为固定词缀的稀有装备。请核对防御、品质和需求，特殊底材、插槽与范围值暂不支持。";

pub fn supported(slot: &str) -> bool {
    ring_slot(slot)
        || matches!(
            slot,
            "Boots" | "Gloves" | "Body Armour" | "Helmet" | "Belt" | "Amulet"
        )
}

pub fn ring_slot(slot: &str) -> bool {
    matches!(slot, "Ring 1" | "Ring 2")
}

pub struct Swap {
    pub slot: String,
    pub original: String,
    pub name: String,
    pub modified: Snapshot,
    pub mods: Vec<String>,
    pub known_level: bool,
    pub defences: std::collections::BTreeMap<String, u16>,
}

struct Gear {
    raw: String,
    label: String,
    mods: Vec<String>,
    known_level: bool,
    defences: std::collections::BTreeMap<String, u16>,
}

fn number(raw: &str, max: u16) -> Option<u16> {
    if raw.is_empty() || raw.len() > 3 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok().filter(|n| *n > 0 && *n <= max)
}

fn translate(s: &str) -> Option<String> {
    let parts = s.split_ascii_whitespace().collect::<Vec<_>>();
    if let [first, "to", ..] = parts.as_slice() {
        let (value, target) = s.split_once(" to ")?;
        let plus = first.strip_prefix('+')?;
        if matches!(
            target,
            "Fire Resistance"
                | "Cold Resistance"
                | "Lightning Resistance"
                | "Chaos Resistance"
                | "all Elemental Resistances"
        ) {
            number(plus.strip_suffix('%')?, 100)?;
        } else if matches!(
            target,
            "maximum Life"
                | "maximum Mana"
                | "Strength"
                | "Dexterity"
                | "Intelligence"
                | "all Attributes"
        ) {
            number(plus, 300)?;
        } else {
            return None;
        }
        return Some(format!("{value} to {target}"));
    }
    if let ["Adds", lo, "to", hi, el, "Damage", "to", "Attacks"] = parts.as_slice()
        && matches!(*el, "Physical" | "Fire" | "Cold" | "Lightning" | "Chaos")
    {
        let (a, b) = (number(lo, 200)?, number(hi, 300)?);
        return (a <= b).then(|| format!("Adds {a} to {b} {el} Damage to Attacks"));
    }
    if let [val, "increased", kind, "Damage"] = parts.as_slice()
        && matches!(
            *kind,
            "Fire" | "Cold" | "Lightning" | "Physical" | "Chaos" | "Elemental"
        )
    {
        let v = number(val.strip_suffix('%')?, 150)?;
        return Some(format!("{v}% increased {kind} Damage"));
    }
    let cn = parts.join("");
    for (word, english) in [
        ("生命上限", "maximum Life"),
        ("最大生命", "maximum Life"),
        ("魔力上限", "maximum Mana"),
        ("最大魔力", "maximum Mana"),
        ("力量", "Strength"),
        ("敏捷", "Dexterity"),
        ("智慧", "Intelligence"),
        ("智力", "Intelligence"),
        ("全属性", "all Attributes"),
        ("所有属性", "all Attributes"),
    ] {
        if let Some(value) = cn.strip_suffix(word).and_then(|v| v.strip_prefix('+')) {
            return Some(format!("+{} to {english}", number(value, 300)?));
        }
    }
    for (word, english) in [
        ("火焰", "Fire"),
        ("冰霜", "Cold"),
        ("冰冷", "Cold"),
        ("闪电", "Lightning"),
        ("混沌", "Chaos"),
        ("物理", "Physical"),
        ("元素", "Elemental"),
    ] {
        if !matches!(english, "Physical" | "Elemental")
            && let Some(value) = cn
                .strip_prefix(&format!("{word}抗性+"))
                .and_then(|v| v.strip_suffix('%'))
        {
            return Some(format!("+{}% to {english} Resistance", number(value, 100)?));
        }
        if let Some(value) = cn
            .strip_prefix(&format!("{word}伤害提高"))
            .and_then(|v| v.strip_suffix('%'))
        {
            return Some(format!(
                "{}% increased {english} Damage",
                number(value, 150)?
            ));
        }
        if english != "Elemental"
            && let Some(value) = cn
                .strip_prefix("攻击附加")
                .and_then(|v| v.strip_suffix(&format!("{word}伤害")))
        {
            let range = value.strip_suffix("基础").unwrap_or(value);
            let (lo, hi) = range.split_once(['-', '至', '—'])?;
            let (a, b) = (number(lo, 200)?, number(hi, 300)?);
            return (a <= b).then(|| format!("Adds {a} to {b} {english} Damage to Attacks"));
        }
    }
    if let Some(value) = cn
        .strip_prefix("所有元素抗性+")
        .and_then(|v| v.strip_suffix('%'))
    {
        return Some(format!(
            "+{}% to all Elemental Resistances",
            number(value, 100)?
        ));
    }
    None
}

fn ring(input: &str, level: u8) -> Result<Gear> {
    if input.len() > 4096 || input.lines().count() > 36 {
        return Err(BAD);
    }
    let normalized = input.replace('：', ":");
    let mut lines = normalized
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "--------");
    let mut rarity = lines.next().ok_or(BAD)?.replace(' ', "");
    if matches!(
        rarity.as_str(),
        "物品类别:戒指" | "物品种类:戒指" | "物品类型:戒指" | "物品分类:戒指" | "ItemClass:Rings"
    ) {
        rarity = lines.next().ok_or(BAD)?.replace(' ', "");
    }
    if !matches!(
        rarity.as_str(),
        "稀有度:稀有" | "Rarity:RARE" | "Rarity:Rare"
    ) {
        return Err(BAD);
    }
    let name = lines.next().ok_or(BAD)?;
    if !plain(name, 60)
        || !name
            .chars()
            .all(|ch| ch.is_alphanumeric() || " '-·".contains(ch))
    {
        return Err(BAD);
    }
    let (base, min_level) = match lines.next().ok_or(BAD)? {
        "Ruby Ring" | "红玉戒指" => ("Ruby Ring", 8),
        "Sapphire Ring" | "蓝玉戒指" => ("Sapphire Ring", 12),
        "Topaz Ring" | "黄玉戒指" => ("Topaz Ring", 16),
        "Amethyst Ring" | "紫晶戒指" => ("Amethyst Ring", 20),
        "Lazuli Ring" | "青金戒指" => ("Lazuli Ring", 1),
        "Iron Ring" | "锻铁戒指" => ("Iron Ring", 1),
        _ => return Err(BAD),
    };
    let mut mods = vec![];
    let (mut item_level, mut required) = (None, None);
    let mut declared = false;
    for line in lines {
        let key = line.replace(' ', "");
        if let Some((prefix, value)) = key.split_once(':') {
            match prefix {
                "物品等级" | "ItemLevel" if item_level.is_none() => {
                    item_level = Some(number(value, 100).ok_or(BAD)?)
                }
                "需求" | "需求等级" | "等级" | "LevelReq" | "Level" | "RequiresLevel"
                    if required.is_none() && !value.is_empty() =>
                {
                    let n = number(value.strip_prefix("等级").unwrap_or(value), 100).ok_or(MOD)?;
                    required = Some(n);
                }
                "需求" | "Requirements" if value.is_empty() => (),
                "Implicits" if value == "1" && !declared && mods.is_empty() => declared = true,
                "Quality" | "品质" if matches!(value, "0" | "0%") => (),
                _ => return Err(MOD),
            }
        } else {
            let clean = if mods.is_empty() {
                line.strip_suffix(" (implicit)")
                    .or_else(|| line.strip_suffix(" (固有)"))
                    .unwrap_or(line)
            } else {
                line
            };
            mods.push(translate(clean).ok_or(MOD)?);
        }
    }
    if !(2..=7).contains(&mods.len()) || item_level.is_none() {
        return Err(BAD);
    }
    if required.unwrap_or(min_level).max(min_level) > u16::from(level) {
        return Err("当前基线等级达不到这枚戒指的装备需求。");
    }
    let first = &mods[0];
    let implicit = match base {
        "Iron Ring" => first == "Adds 1 to 4 Physical Damage to Attacks",
        "Lazuli Ring" => (20..=30).any(|v| first == &format!("+{v} to maximum Mana")),
        _ => {
            let (kind, range) = match base {
                "Ruby Ring" => ("Fire", 20..=30),
                "Sapphire Ring" => ("Cold", 20..=30),
                "Topaz Ring" => ("Lightning", 20..=30),
                _ => ("Chaos", 7..=13),
            };
            range
                .into_iter()
                .any(|v| first == &format!("+{v}% to {kind} Resistance"))
        }
    };
    if !implicit {
        return Err("请检查戒指基底。第一行属性必须是该基底的完整固有词缀。");
    }
    let req = required
        .map(|v| format!("LevelReq: {v}\n"))
        .unwrap_or_default();
    let raw = format!(
        "Rarity: RARE\nCampfire Trial\n{base}\nItem Level: {}\n{req}Implicits: 1\n{}",
        item_level.ok_or(BAD)?,
        mods.join("\n")
    );
    Ok(Gear {
        defences: Default::default(),
        raw,
        label: format!("{name} · {base}"),
        mods,
        known_level: required.is_some(),
    })
}

fn fixed(raw: &str, max: u16) -> Option<u16> {
    if raw.is_empty() || raw.len() > 4 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok().filter(|v| *v <= max)
}

fn armour_mod(text: &str) -> Option<String> {
    let cn = text.replace(' ', "");
    for (word, english) in [
        ("护甲", "Armour"),
        ("闪避值", "Evasion Rating"),
        ("能量护盾上限", "maximum Energy Shield"),
    ] {
        if let Some(v) = cn.strip_prefix('+').and_then(|s| s.strip_suffix(word)) {
            return Some(format!("+{} to {english}", number(v, 999)?));
        }
    }
    for (word, english) in [
        ("移动速度", "Movement Speed"),
        ("护甲", "Armour"),
        ("闪避值", "Evasion Rating"),
        ("能量护盾", "Energy Shield"),
    ] {
        if let Some(v) = cn
            .strip_prefix(&format!("{word}提高"))
            .and_then(|s| s.strip_suffix('%'))
        {
            let n = number(v, if word == "移动速度" { 45 } else { 300 })?;
            return Some(format!("{n}% increased {english}"));
        }
    }
    translate(text)
}

fn armour(input: &str, level: u8, slot: &str, from_snapshot: bool) -> Result<Gear> {
    if input.len() > 4096 || input.lines().count() > 36 {
        return Err(DEFENCE);
    }
    let normalized = input.replace('：', ":");
    let mut lines = normalized
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "--------");
    let mut first = lines.next().ok_or(DEFENCE)?.replace(' ', "");
    if slot == "Boots"
        && matches!(
            first.as_str(),
            "物品类别:靴子"
                | "物品类别:鞋子"
                | "物品种类:鞋子"
                | "物品种类:靴子"
                | "ItemClass:Boots"
        )
    {
        first = lines.next().ok_or(DEFENCE)?.replace(' ', "");
    }
    if !matches!(
        first.as_str(),
        "稀有度:稀有" | "Rarity:RARE" | "Rarity:Rare"
    ) {
        return Err(DEFENCE);
    }
    let name = lines.next().ok_or(DEFENCE)?;
    if !plain(name, 60)
        || !name
            .chars()
            .all(|ch| ch.is_alphanumeric() || " '-·".contains(ch))
    {
        return Err(DEFENCE);
    }
    let original = lines.next().ok_or(DEFENCE)?;
    let (base, cn) = match original {
        "粗制胫甲" => ("Rough Greaves", true),
        "铁锻胫甲" => ("Iron Greaves", true),
        "青铜胫甲" => ("Bronze Greaves", true),
        "坚石胫甲" => ("Stone Greaves", true),
        other
            if other.len() <= 70
                && other
                    .chars()
                    .all(|c| c.is_ascii_alphabetic() || " '-".contains(c)) =>
        {
            (other, false)
        }
        _ => return Err(DEFENCE),
    };
    if cn && slot != "Boots" || !from_snapshot && slot != "Boots" {
        return Err(DEFENCE);
    }
    let (mut item_level, mut required, mut quality, mut implicits) = (None, None, None, None);
    let mut defences = std::collections::BTreeMap::new();
    let mut mods = Vec::new();
    for line in lines {
        if let Some((left, right)) = line.split_once(':') {
            let value = right.trim();
            match left.trim() {
                "需求" | "Requirements" if value.is_empty() => (),
                "等级" | "需求等级" | "LevelReq" | "Level" | "Requires Level"
                    if required.is_none() =>
                {
                    required = Some(number(value, 100).ok_or(DEFENCE)?)
                }
                "Item Level" | "物品等级" if item_level.is_none() => {
                    item_level = Some(number(value, 100).ok_or(DEFENCE)?)
                }
                "品质" | "Quality" if quality.is_none() => {
                    quality = Some(
                        fixed(value.trim_start_matches('+').trim_end_matches('%'), 20)
                            .ok_or(DEFENCE)?,
                    )
                }
                "Implicits" if implicits.is_none() && mods.is_empty() => {
                    implicits = Some(fixed(value, 2).ok_or(DEFENCE)?)
                }
                k @ ("护甲" | "Armour" | "Evasion" | "Energy Shield" | "Runic Ward") => {
                    let key = match k {
                        "护甲" => "Armour",
                        "Energy Shield" => "EnergyShield",
                        "Runic Ward" => "Ward",
                        k => k,
                    };
                    if defences
                        .insert(key.into(), fixed(value, 9999).ok_or(DEFENCE)?)
                        .is_some()
                    {
                        return Err(DEFENCE);
                    }
                }
                _ => return Err(DEFENCE),
            }
        } else {
            let translated = if cn {
                armour_mod(line).ok_or(MOD)?
            } else {
                // The second pass compares all of these exact lines against
                // PoB's parsed list. No custom, variable, or inline markup.
                if !line.is_ascii()
                    || !plain(line, 180)
                    || line.contains(['{', '}', '[', ']', '(', ')', ';', '\\', '/', '"'])
                {
                    return Err(MOD);
                }
                line.to_string()
            };
            mods.push(translated);
        }
    }
    if required.is_some_and(|n| n > u16::from(level)) {
        return Err("当前基线等级达不到候选装备的等级需求。");
    }
    let implied = if cn { 0 } else { implicits.ok_or(DEFENCE)? };
    if mods.len() <= implied as usize
        || mods.len() > implied as usize + 6
        || cn && (!defences.contains_key("Armour") || implicits.unwrap_or(0) != 0)
    {
        return Err(DEFENCE);
    }
    let req = required
        .map(|v| format!("LevelReq: {v}\n"))
        .unwrap_or_default();
    let raw = format!(
        "Rarity: RARE\nCampfire Trial\n{base}\nItem Level: {}\nQuality: {}\n{req}Implicits: {implied}\n{}",
        item_level.ok_or(DEFENCE)?,
        quality.unwrap_or(0),
        mods.join("\n")
    );
    Ok(Gear {
        raw,
        label: format!("{name} · {base}"),
        mods,
        known_level: required.is_some(),
        defences,
    })
}

pub fn prepare(base: &Snapshot, other: Option<&Snapshot>, input: Candidate) -> Result<Swap> {
    let other_item = matches!(input, Candidate::Other { .. });
    let (slot, item, ranges) = match input {
        Candidate::Paste { slot, item } => (slot, item, vec![]),
        Candidate::Other { slot } => {
            let snapshot = other.ok_or(MISSING)?;
            snapshot.require_ready()?;
            let node = snapshot.equipped(&slot)?;
            if node.attrs.len() != 1 {
                return Err(MOD);
            }
            (slot, node.text, node.children)
        }
    };
    if !supported(&slot) {
        return Err(SLOT);
    }
    let original = base
        .info
        .slots
        .iter()
        .find(|s| s.slot == slot)
        .ok_or(SLOT)?;
    let item = if ring_slot(&slot) {
        ring(&item, base.info.level)?
    } else {
        armour(&item, base.info.level, &slot, other_item)?
    };
    // A real SaveDB("code") export writes a legacy ModRange record even
    // for fixed-value modifiers. Preserve it only for the same ordered lines.
    let mut ids = std::collections::BTreeSet::new();
    for range in &ranges {
        let id = range.value("id").parse::<usize>().map_err(|_| MOD)?;
        if range.name != "ModRange" || !(1..=item.mods.len()).contains(&id) || !ids.insert(id) {
            return Err(MOD);
        }
    }
    let modified = base.swap(&slot, item.raw, ranges)?;
    Ok(Swap {
        slot,
        original: original.name.clone(),
        name: item.label,
        modified,
        mods: item.mods,
        known_level: item.known_level,
        defences: item.defences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const CN: &str = "物品类别：戒指\n稀有度: 稀有\n青枫\n红玉戒指\n--------\n需求：\n等级: 32\n--------\n物品等级: 82\n--------\n火焰抗性 +30%\n--------\n+29 生命上限\n攻击附加 22 - 38 火焰伤害";
    #[test]
    fn limited_explicit_translation_never_drops_a_line() {
        let result = ring(CN, 85).unwrap();
        assert_eq!(
            result.mods,
            [
                "+30% to Fire Resistance",
                "+29 to maximum Life",
                "Adds 22 to 38 Fire Damage to Attacks"
            ]
        );
        assert!(result.raw.contains("LevelReq: 32\nImplicits: 1"));
        assert!(ring(CN, 25).is_err());
        for bad in [
            "未知词缀",
            "质量: 4",
            "火焰抗性 +40 (25-40)%",
            "Level: 4",
            "插槽: S",
            "Grants Skill: x",
            "https://example.org/",
        ] {
            assert!(ring(&format!("{CN}\n{bad}"), 85).is_err());
        }
        assert!(ring(&CN.replace("红玉", "蓝玉"), 85).is_err());
    }
}
