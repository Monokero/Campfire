//! Structural/privacy boundary. Keep only localized equipment fields; the
//! existing price.ts parser handles modifiers, tiers, and the numeric values.
use campfire_protocol::perception::Equipment;

pub(super) fn safe(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max
        && !s.chars().any(|c| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        && !s.contains(['<', '>', '@', '/', '\\', '\u{60}', '|'])
        && !s.to_ascii_lowercase().contains("sk-")
}

fn header(line: &str) -> Option<(String, &str)> {
    let (k, v) = line.split_once([':', '：'])?;
    Some((k.split_whitespace().collect(), v.trim()))
}

fn metric(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_digit())
        && [
            "等级",
            "品质",
            "生命",
            "精魂",
            "护甲",
            "能量护盾",
            "闪避",
            "格挡",
            "魔力",
            "速度",
            "几率",
            "每秒",
            "伤害",
            "抗性",
            "技能",
            "命中",
            "力量",
            "敏捷",
            "智力",
            "属性",
            "武器",
            "攻击",
            "药剂",
            "减少",
            "提高",
            "增加",
            "上限",
            "恢复",
            "晕眩",
            "闪电",
            "冰冷",
            "火焰",
            "混沌",
            "致命",
            "暴击",
            "数量",
            "稀有度",
            "穿透",
            "范围",
            "持续时间",
        ]
        .iter()
        .any(|k| s.contains(k))
}

fn field(line: &str) -> Option<String> {
    if line.starts_with(['{', '｛']) {
        let group = if line.contains("符文") || line.contains("灵核") {
            "符文"
        } else if ["基底", "固定", "固有", "隐式"]
            .iter()
            .any(|k| line.contains(k))
        {
            "基底"
        } else {
            "词缀"
        };
        let rank = ["等阶", "阶级", "阶层", "位阶", "Tier"]
            .into_iter()
            .find_map(|k| {
                let (_, tail) = line.split_once(k)?;
                let n: String = tail
                    .trim_start_matches([' ', ':', '：'])
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .take(2)
                    .collect();
                (!n.is_empty()).then(|| format!(" 等阶 {n}"))
            })
            .unwrap_or_default();
        return Some(format!("{{ {group}{rank} }}"));
    }
    if line.len() >= 4 && line.bytes().all(|b| b == b'-') {
        return Some("--------".into());
    }
    if !safe(line, 160)
        || [
            "需求",
            "需要",
            "等级",
            "要求",
            "备注",
            "卖家",
            "账号",
            "帐号",
            "标价",
            "售价",
            "价格",
            "昵称",
            "注释",
            "点击",
            "按住",
            "右键",
            "引路石掉落",
            "物品掉落",
        ]
        .iter()
        .any(|k| line.starts_with(k))
        || line.contains(['~', '。', '？', '！', '“'])
    {
        return None;
    }
    if matches!(line, "未鉴定" | "未辨识" | "已腐化" | "被腐化" | "腐化") {
        return Some(line.into());
    }
    if let Some((key, val)) = header(line) {
        if matches!(
            key.as_str(),
            "插槽" | "镶孔" | "孔数" | "获得技能" | "授予技能" | "提供技能"
        ) || (matches!(
            key.as_str(),
            "物品等级"
                | "品质"
                | "护甲"
                | "护甲值"
                | "闪避"
                | "闪避值"
                | "能量护盾"
                | "精魂"
                | "格挡几率"
                | "格挡率"
                | "每秒攻击次数"
                | "暴击率"
                | "暴击几率"
                | "物理伤害"
                | "元素伤害"
                | "火焰伤害"
                | "冰霜伤害"
                | "冰冷伤害"
                | "闪电伤害"
                | "混沌伤害"
                | "攻击速度"
                | "药剂充能"
                | "武器范围"
                | "武器距离"
        ) && val.bytes().any(|b| b.is_ascii_digit()))
        {
            return Some(format!("{key}：{val}"));
        }
        return None;
    }
    metric(line).then(|| line.to_owned())
}

pub(super) fn reduce(text: &str) -> Option<Equipment> {
    if !crate::price_key::looks_like_item(text) || text.to_ascii_lowercase().contains("sk-") {
        return None;
    }
    let mut lines = text.trim().lines().map(str::trim).filter(|s| !s.is_empty());
    let mut first = header(lines.next()?)?;
    let mut category = String::new();
    if matches!(
        first.0.as_str(),
        "物品类别" | "物品种类" | "物品类型" | "物品分类"
    ) {
        if !safe(first.1, 32) || first.1.contains("通货") || first.1.contains("宝石") {
            return None;
        }
        category = first.1.to_owned();
        first = header(lines.next()?)?;
    }
    if first.0 != "稀有度"
        || !matches!(
            first.1,
            "普通"
                | "魔法"
                | "稀有"
                | "传奇"
                | "独特"
                | "普通物品"
                | "魔法物品"
                | "稀有物品"
                | "传奇物品"
        )
    {
        return None;
    }
    let mut names = Vec::new();
    loop {
        let name = lines.next()?;
        if name.len() >= 4 && name.bytes().all(|b| b == b'-') {
            break;
        }
        if !safe(name, 72) || name.contains([':', '：', '{', '}', '~']) || names.len() >= 2 {
            return None;
        }
        names.push(name.to_owned());
    }
    if names.is_empty() {
        return None;
    }
    let mut fields = Vec::new();
    let mut length = 0;
    let mut concrete = false;
    for (i, line) in lines.enumerate() {
        if i >= 235 || header(line).is_some_and(|(k, _)| k == "稀有度") || line.starts_with("堆叠")
        {
            return None;
        }
        if let Some(s) = field(line) {
            length += s.len();
            if length > 16_384 {
                return None;
            }
            concrete |= !s.starts_with('{') && s != "--------";
            fields.push(s);
        }
    }
    concrete.then(|| Equipment {
        category,
        rarity: first.1.into(),
        names,
        fields,
    })
}

pub(super) fn heading(item: &Equipment) -> String {
    format!(
        "已收到「{}」",
        item.names[0].chars().take(16).collect::<String>()
    )
}

// Only unambiguous scalars are safe to repeat without a visible workbench.
// Exclude ranges, conditions with multiple numbers, pseudo totals, item level
// and sockets. A bracketed roll range is not the value printed on the item.
fn scalar(line: &str, group: &str) -> Option<(u8, String, String)> {
    let mut text = line.to_owned();
    let panel = header(line);
    let mut source = if panel.is_some() { "" } else { group };
    if let Some((key, _)) = &panel
        && matches!(
            key.as_str(),
            "物品等级" | "插槽" | "镶孔" | "孔数" | "获得技能" | "提供技能" | "授予技能"
        )
    {
        return None;
    }
    while let Some(open) = text.find(['(', '（']) {
        let rest = &text[open..];
        let end = rest.find([')', '）'])?;
        let value = rest[..end].trim_start_matches(['(', '（']).trim();
        match value {
            "augmented" | "enhanced" | "已增强" | "crafted" => {}
            "implicit" | "固有" | "基底属性" => source = "自带 · ",
            "rune" | "符文" | "灵核" => source = "符文 · ",
            _ if value.contains(['-', '至', '~'])
                && value
                    .chars()
                    .all(|c| c.is_ascii_digit() || "+-~. 至".contains(c)) => {}
            _ => return None,
        }
        let close = open + end + rest[end..].chars().next()?.len_utf8();
        let begin = text[..open].trim_end().len();
        text.replace_range(begin..close, "");
    }
    let at = text.find(|c: char| c.is_ascii_digit())?;
    let before = &text[..at];
    let start = if before.ends_with(['-', '+']) {
        at - 1
    } else {
        at
    };
    let end = at
        + text[at..]
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(text.len() - at);
    let value = text[start..end].parse::<f64>().ok()?;
    if !value.is_finite()
        || value.abs() > 9_007_199_254_740_991.
        || text[end..].bytes().any(|c| c.is_ascii_digit())
    {
        return None;
    }
    let after = text[end..].trim_start();
    let (unit, suffix) = after.strip_prefix('%').map_or(("", after), |s| ("%", s));
    let title = if let Some((key, _)) = &panel {
        if !suffix.is_empty() || text[..start].trim_end().trim_end_matches('：') != key {
            return None;
        }
        key.clone()
    } else {
        format!("{}{}", &text[..start], suffix)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let label = format!("{source}{title}");
    let line = format!("{label} {value}{unit}");
    if title.is_empty() || !metric(&line) || !safe(&line, 18) {
        return None;
    }
    let priority = if ["移动速度", "生命上限", "最大生命"]
        .iter()
        .any(|s| title.contains(s))
        || title.contains("技能") && title.contains("等级")
    {
        1
    } else if ["速度", "抗性", "精魂", "暴击"]
        .iter()
        .any(|s| title.contains(s))
    {
        2
    } else if panel.is_some() {
        3
    } else {
        4
    };
    Some((priority, label, line))
}

pub(super) fn defaults(item: &Equipment) -> Vec<String> {
    let mut group = "";
    let mut rows = Vec::new();
    for field in &item.fields {
        if field.starts_with('{') || field == "--------" {
            group = if field.contains("符文") {
                "符文 · "
            } else if field.contains("基底") {
                "自带 · "
            } else {
                ""
            };
        } else if let Some(row) = scalar(field, group) {
            rows.push(row);
        }
    }
    rows.sort_by_key(|r| r.0);
    rows.iter()
        .filter(|r| rows.iter().filter(|other| r.1 == other.1).count() == 1)
        .take(3)
        .map(|r| r.2.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOT: &str = "物品类别: 靴子\n稀 有 度: 稀有\n风影\n铁靴\n--------\n物品等级: 55\n{ 后缀属性 \"演示\" （等阶：2） }\n火焰抗性 +30 (26-31)%";

    #[test]
    fn reject_unrelated_currency_duplicate_and_secrets() {
        for body in [
            "hello".into(),
            "稀有度: 通货\n神圣石\n--------\n堆叠数量: 2".into(),
            "稀有度: 稀有\n名字\n--------\n随便写的东西".into(),
            format!("{BOOT}\n{BOOT}"),
            format!("{BOOT}\nSK-test-only-not-a-key"),
        ] {
            assert!(reduce(&body).is_none());
        }
    }

    #[test]
    fn keep_tier_and_known_stats_not_seller_prose_or_listing() {
        let card = reduce(&format!(
            "{BOOT}\n备注: ~price 18 exalted\n账号: 玩家甲\n取消全部贴屏"
        ))
        .unwrap();
        assert_eq!(card.names, ["风影", "铁靴"]);
        assert_eq!(
            card.fields,
            ["物品等级：55", "{ 词缀 等阶 2 }", "火焰抗性 +30 (26-31)%"]
        );
        assert_eq!(heading(&card), "已收到「风影」");
        assert_eq!(defaults(&card), ["火焰抗性 30%"]);
    }

    #[test]
    fn quick_rows_use_exact_printed_values_and_skip_duplicate_or_ambiguous_stats() {
        let card = reduce(&format!("{BOOT}\n护甲: 125 (augmented)\n移动速度提高 30 (26-31)%\n+90 (88-99) 最大生命\n物理伤害：3 至 9")).unwrap();
        assert_eq!(
            defaults(&card),
            ["移动速度提高 30%", "最大生命 90", "火焰抗性 30%"]
        );
        let card = reduce(&format!(
            "{BOOT}\n火焰抗性 +12%\n护甲: 125 (augmented)\n物理伤害：3 至 9"
        ))
        .unwrap();
        assert_eq!(defaults(&card), ["护甲 125"]);
    }
}
