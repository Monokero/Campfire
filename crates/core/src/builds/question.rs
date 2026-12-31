//! The advisor gets a short, editable question only after an explicit claim.
//! The whole local route, item labels, arbitrary notes, links and PoB code must
//! never cross that boundary. Every displayed label comes from this allowlist.
use super::{BUSY, CORRUPT, Duration, Instant, Report, Result, Source, Store, UNKNOWN, new_id};
use campfire_protocol::builds::{Metrics, QuestionKind, VERSION};

pub(super) const EXPIRED: &str = "提问内容已失效，请重新核对后再试。";
const MAX: usize = 300;

pub(super) struct Ticket {
    pub id: String,
    pub text: String,
    expires: Instant,
}

impl Ticket {
    pub fn expired(&self, now: Instant) -> bool {
        now >= self.expires
    }

    pub fn issue(store: &Store, kind: QuestionKind, now: Instant) -> Result<Self> {
        if store.owner.is_none() {
            return Err(UNKNOWN);
        }
        if store.storage_error {
            return Err(CORRUPT);
        }
        if store.job.is_some() {
            return Err(BUSY);
        }
        let text = match kind {
            QuestionKind::Route => route(store)?,
            QuestionKind::Report => report(store.report.as_ref().ok_or(EXPIRED)?),
        };
        if text.chars().count() > MAX {
            return Err("提问摘要过长，请重新核对。");
        }
        Ok(Self {
            id: new_id()?,
            text,
            expires: now + Duration::from_secs(120),
        })
    }
}

fn skill(raw: &str) -> &'static str {
    match raw {
        "Infernal Step" | "地狱阔步" | "火闪打" | "地狱阔步（火闪打）" => {
            "地狱阔步（火闪打）"
        }

        _ => "技能待补充",
    }
}

fn attribute(raw: &str) -> Option<String> {
    // Reconstruct a numeric value instead of stripping a few special chars
    // from user text. A partial match must never reinterpret "<75%" as "75%".
    let start = raw
        .find(|c: char| c.is_ascii_digit() || c == '+')
        .unwrap_or(raw.len());
    let name = match raw[..start].trim() {
        "火抗" | "火焰抗性" => "火抗",
        "冰抗" | "冰霜抗性" => "冰抗",
        "电抗" | "闪电抗性" => "电抗",
        "混抗" | "混沌抗性" => "混沌抗性",
        "元素抗性" => "元素抗性",
        "生命" | "最大生命" | "最大生命值" => "生命",
        "护盾" | "能量护盾" => "能量护盾",
        "护甲" => "护甲",
        "闪避" => "闪避",
        "格挡" | "格挡率" => "格挡",
        "力量" => "力量",
        "敏捷" => "敏捷",
        "智慧" => "智慧",
        "魔力" => "魔力",
        "精魂" => "精魂",
        "生命回复" => "生命回复",
        "生命偷取" => "生命偷取",
        "命中" => "命中",
        "攻击速度" | "攻速" => "攻速",
        "移动速度" | "移速" => "移速",
        "暴击率" => "暴击率",
        _ => return None,
    };
    let suffix = raw[start..].trim();
    if suffix.is_empty() {
        return Some(name.into());
    }
    let (sign, number) = suffix.strip_prefix('+').map_or(("", suffix), |n| ("+", n));
    let (number, unit) = number.strip_suffix('%').map_or((number, ""), |n| (n, "%"));
    if number.len() > 5 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u32 = number.parse().ok()?;
    Some(format!("{name} {sign}{value}{unit}"))
}

fn route(store: &Store) -> Result<String> {
    let book = &store.book;
    let plan = book
        .plans
        .iter()
        .find(|p| p.id.is_some() && p.id == book.active)
        .ok_or(EXPIRED)?;
    let stage = plan.stages.get(plan.done).ok_or(EXPIRED)?;
    let level = match (book.manual_level, store.level) {
        (Some(n), _) => format!("手填 {n} 级"),
        (_, Some(n)) => format!("已核对 {n} 级"),
        _ => "当前等级待核".into(),
    };
    let goal = stage
        .level
        .map_or_else(|| "目标等级未设".to_string(), |n| format!("目标 {n} 级"));
    let attrs = stage
        .attributes
        .iter()
        .filter_map(|a| attribute(a))
        .collect::<Vec<_>>();
    let targets = if attrs.is_empty() {
        "目标属性待补充".to_string()
    } else {
        format!("目标属性 {}", attrs.join("、"))
    };
    let mut text = format!(
        "手写路线，{}，{level}，阶段 {}/{}，{goal}。{targets}。",
        skill(&plan.skill),
        plan.done + 1,
        plan.stages.len()
    );
    if attrs.len() < stage.attributes.len() {
        text.push_str("部分属性未识别。")
    }
    if !stage.node.is_empty() {
        text.push_str("有待点大点。")
    }
    if !stage.condition.is_empty() {
        text.push_str("有未核对的前置条件。")
    }
    if !stage.upgrade.is_empty() {
        text.push_str("有换装计划。")
    }
    text.push_str("自填名称和备注已省略。以上仅为目标，尚未核对本人装备、天赋和实际差额。下一步应先核实什么？");
    Ok(text)
}

fn value(n: Option<f64>) -> String {
    match n.filter(|n| n.is_finite() && n.abs() < 1e10) {
        Some(n) => format!("{n:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned(),
        None => "待核".to_string(),
    }
}

fn report(r: &Report) -> String {
    let c = &r.conditions;
    let source = match r.source {
        Source::Current => "本人快照",
        Source::Target => "目标快照",
    };
    let slot = match r.slot.as_deref() {
        Some("Ring 1") => "戒指 1",
        Some("Ring 2") => "戒指 2",
        Some("Boots") => "鞋子",
        Some("Helmet") => "头盔",
        Some("Body Armour") => "胸甲",
        Some("Gloves") => "手套",
        Some("Amulet") => "项链",
        Some("Belt") => "腰带",
        Some(_) => "单件换装",
        None => "基线",
    };
    let enemy = match c.boss.as_str() {
        "Pinnacle" => "巅峰首领",
        "Boss" => "首领",
        "None" => "普通敌人",
        _ => "敌人",
    };
    let dual = if c.dual { "双持" } else { "非双持" };
    let mut text = format!(
        "PoB2 {VERSION} {source} {} 级，{}，{enemy} {} 级，武器组 {} {dual}。{slot}",
        c.level,
        skill(&c.skill),
        c.monster_level,
        c.weapon_set
    );
    if r.after.is_some() {
        text.push_str("同配置换前→换后")
    }
    text.push('。');
    let mut limit =
        String::from("静态估算，穿戴需求、切手、触发、承伤和回复待核，不能判断死亡或持续循环。");
    if c.oro_limited {
        limit.push_str("不计嵌珠和自动得球，不能代表实战续航。")
    }
    limit.push_str("下一步先核实什么？");
    let mut add = |label: &str, get: fn(&Metrics) -> Option<f64>, unit: &str| {
        let mut field = format!("{label}{}", value(get(&r.before)));
        if let Some(m) = &r.after {
            field.push_str(&format!("→{}", value(get(m))))
        }
        field.push_str(unit);
        field.push('。');
        if text.chars().count() + field.chars().count() + limit.chars().count() <= MAX {
            text.push_str(&field)
        }
    };
    add("可用生命", |m| Some(m.available_life), "");
    let infernal = c.skill == "Infernal Step";
    if infernal || r.before.self_hit.is_some_and(|n| n > 0.0) {
        add("单次自伤", |m| m.self_hit, "");
        add("火抗", |m| Some(m.fire_resist), "%");
    }
    add("直击 DPS ", |m| m.total_dps, "");
    if r.slot.as_deref() == Some("Boots") {
        add("移速加成", |m| m.movement, "%")
    }
    if infernal {
        add("生命回复", |m| m.regen, "/秒");
        add("生命偷取", |m| m.leech, "/秒");
    } else {
        add("有效生命", |m| m.effective_life, "");
        add("护盾", |m| Some(m.energy_shield), "");
    }
    if infernal {
        let layers = format!("奉献之焰 {} 层。", value(c.flames));
        if text.chars().count() + layers.chars().count() + limit.chars().count() <= MAX {
            text.push_str(&layers)
        }
    }
    text.push_str(&limit);
    text
}
