//! Original, conditional advice for the 1.0 season. Verify against
//! https://poe2db.tw/cn/Conquerors_of_Wraeclast and .../Conquerors_of_Wraeclast_league.
//! The campaign index is never input to the threat ranking.
use campfire_protocol::tactics::{Enemy, Formation, Reserve, Squad};

fn replacement(reserve: Option<Reserve>) -> Option<&'static str> {
    match reserve? {
        Reserve::Ezomyte => Some("艾兹麦士兵"),
        Reserve::Faridun => Some("法里顿重装步兵"),
        Reserve::Lost => Some("失落之民蛮兵"),
        Reserve::Gemling => Some("古灵盾卫"),
        Reserve::Unavailable => None,
    }
}

fn lane(i: usize) -> String {
    format!("{}第{}列", if i < 4 { "后排" } else { "前排" }, i % 4 + 1)
}

fn aim(squads: &[(usize, &Squad)], target: &str, reason: &str) -> String {
    if squads.iter().any(|(_, s)| s.count.is_none()) {
        return format!("先处理{target}，{reason}。队数和位置请现场复核。");
    }
    match squads {
        [(pos, unit)] => format!(
            "先打{}{target}（{}），{reason}。",
            lane(*pos),
            unit.count.unwrap()
        ),
        [(a, _), (b, _)] if *a % 4 == 1 && *b == *a + 1 => {
            let row = if *a < 4 { "后排" } else { "前排" };
            let short = if target == "密教射手" {
                "射手"
            } else {
                target
            };
            format!("先打{row}中间两队{short}，{reason}。")
        }
        [(a, _), (b, _)] => format!("先打{}和{}的{target}，{reason}。", lane(*a), lane(*b)),
        _ => format!("先处理这{}队{target}，{reason}。", squads.len()),
    }
}

pub fn plan(f: &Formation, combat: bool) -> String {
    use Enemy::*;
    let groups = |kind| {
        f.rows
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.as_ref().filter(|s| s.kind == kind).map(|s| (i, s)))
            .collect::<Vec<_>>()
    };
    let archers = groups(Archer);
    let butchers = groups(Butcher);
    let apes = groups(Ape);
    let shields = groups(Shield);
    let ranged = groups(Ranged);
    let a = &f.allies;
    let alt = replacement(f.reserve);
    if f.rows.iter().all(Option::is_none) {
        return "对照本局布阵，点格子标出要核对的敌兵。".into();
    }
    if a == &Default::default() {
        return "请标出准备带的兵种，才能判断克制。".into();
    }
    if a.beasts && !archers.is_empty() {
        if combat {
            return aim(&archers, "密教射手", "保护野兽");
        }
        if !butchers.is_empty() {
            return "射手克野兽，屠夫克人类。少带野兽，别全换成人类。".into();
        }
        return if let Some(name) = alt {
            format!("射手打野兽伤害翻倍。少带野兽，可换{name}抗远程。")
        } else {
            "密教射手打野兽伤害翻倍。尽量少带野兽，留队就先处理射手。".into()
        };
    }
    if a.humans && !butchers.is_empty() {
        return if combat {
            aim(&butchers, "法里顿屠夫", "保护人类部队")
        } else {
            "法里顿屠夫打人类伤害翻倍。减少人类部队，别只看战力。".into()
        };
    }
    // 'block' is specifically an observed adjacency to a blocking ally.
    // It is never derived from a shield, the reserve, or a column number.
    if a.block && !apes.is_empty() {
        return if combat {
            if apes.len() == 1 {
                aim(&apes, "四臂猿", "保住相邻友军的格挡")
            } else {
                "先打紧贴格挡兵的四臂猿，解除格挡压制。".into()
            }
        } else {
            "四臂猿会封住相邻敌军的格挡。让格挡兵离它远些。".into()
        };
    }
    let empowered = groups(Shaman)
        .into_iter()
        .filter(|(i, _)| {
            f.rows.iter().enumerate().any(|(j, slot)| {
                (i.abs_diff(j) == 4 || (i / 4 == j / 4 && i.abs_diff(j) == 1))
                    && slot.is_some_and(|s| matches!(s.kind, Melee | Ape | Butcher | Shield))
            })
        })
        .collect::<Vec<_>>();
    if !empowered.is_empty() {
        return if combat {
            aim(&empowered, "阿扎卡萨满", "削弱相邻近战的火伤")
        } else {
            "萨满强化紧邻的近战。留一条能绕到萨满身边的路线。".into()
        };
    }
    if a.ranged && !shields.is_empty() {
        if !combat {
            return "对面的抗远程兵能减免远程伤害。别只带远程输出。".into();
        }
        if !ranged.is_empty() {
            return aim(&ranged, "远程兵", "避开前线减伤");
        }
        if !archers.is_empty() {
            return aim(&archers, "密教射手", "别让远程火力耗在盾兵身上");
        }
        return "敌方盾兵抗远程，先找未受保护的输出兵。".into();
    }
    if !combat
        && !ranged.is_empty()
        && butchers.is_empty()
        && let Some(name) = alt
    {
        return format!("对面有远程兵，可用{name}承受远程火力。");
    }
    "没发现已确认的克制，优先支援正在受压的友军。".into()
}
