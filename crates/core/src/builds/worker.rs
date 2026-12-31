//! The parent only ever launches its own fixed child entry point. That child
//! revalidates both imports, constructs the single-slot replacement itself and
//! exits after one calculation. No build, string or path is used as a command.
use super::{
    Result, Task,
    candidate::{self, Swap},
    host,
    import::{Check, Snapshot},
    process, runtime,
};
use campfire_protocol::builds::{
    Candidate, Conditions, Metrics, PACKET_LIMIT, Report, Source, TREE, VERSION,
};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Write},
    path::Path,
    process::Stdio,
    thread,
    time::Instant,
};

const FAILED: &str = "未能完成计算。请检查构筑，或关闭高占用程序后重试。";
const CONFIG: &str = "主技能、武器组、敌人或其他计算条件不一致，无法可靠比较。";
const BAD_MOD: &str = "PoB2 无法完整识别装备词缀，已停止试算。请核对英文物品原文。";
const LIMIT: usize = 2 * PACKET_LIMIT + 8192;
const OUTPUT: u64 = 32 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub source: Source,
    pub xml: String,
    pub other: Option<String>,
    pub candidate: Option<Candidate>,
}

#[derive(Serialize)]
struct Sample<'a> {
    xml: &'a str,
    check: &'a Check,
    slot: Option<&'a str>,
    mods: &'a [String],
    defences: Option<&'a std::collections::BTreeMap<String, u16>>,
}

#[derive(Serialize)]
struct Batch<'a> {
    base: Sample<'a>,
    change: Option<Sample<'a>>,
}

#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Row {
    conditions: Conditions,
    metrics: Metrics,
}

fn decode(bytes: &[u8]) -> Result<Vec<Row>> {
    match bytes {
        b"MOD" => Err(BAD_MOD),
        b"DEFENCE" => Err("物品防御值与计算器不符，已停止试算。请检查底材、品质和词缀。"),
        b"ITEM" | b"INACTIVE" | b"ITEMSET" => {
            Err("实际生效的装备或武器组和快照不一致，已停止试算。")
        }
        b"LEVEL" => Err("所选物品的等级需求高于当前基线。"),
        b"CONFIG" | b"CONFIGSET" => Err("有未识别的模拟配置，或 PoB2 改动了该配置，已停止试算。"),
        b"SKILL" | b"GROUP" | b"SKILLSET" => {
            Err("主技能未生效或与快照不一致，请核对技能组和当前武器组。")
        }
        b"CLASS" | b"TREE" => Err("职业、等级或天赋树无法完整还原，已停止试算。"),
        _ => serde_json::from_slice(bytes).map_err(|_| FAILED),
    }
}

fn conditions_ok(c: &Conditions, snapshot: &Snapshot) -> bool {
    c.version == VERSION
        && c.tree == TREE
        && c.level == snapshot.info.level
        && c.class == snapshot.info.class
        && c.ascendancy == snapshot.info.ascendancy
        && c.skill == snapshot.info.skill
        && c.weapon_set == snapshot.check.weapon_set
        && c.monster_level > 0
        && !c.skill.is_empty()
        && !c.skill_id.is_empty()
        && (snapshot.check.skill_id.is_empty() || c.skill_id == snapshot.check.skill_id)
}

fn details(row: &Row, swap: Option<&Swap>) -> Vec<String> {
    let m = &row.metrics;
    let mut warnings = Vec::new();
    if row.conditions.oro_limited {
        warnings.push("静态估算不计嵌珠和自动得球，不能代表实战续航。".into());
    }
    if swap.is_some_and(|s| !s.known_level) {
        warnings.push("候选缺少明确的等级需求，请另核能否穿戴。".into());
    }
    let mut deficits = Vec::new();
    for (label, have, need) in [
        ("力量", m.strength, m.req_str),
        ("敏捷", m.dexterity, m.req_dex),
        ("智慧", m.intelligence, m.req_int),
    ] {
        if let Some(required) = need
            && required > have
        {
            deficits.push(format!("{label}差 {:.0}", required - have))
        }
    }
    if !deficits.is_empty() {
        warnings.push(format!("{}，先核装备和技能需求。", deficits.join("、")));
    }
    if row.conditions.dual {
        warnings.push("按指定武器组计算。双持请核对两把武器、技能用手和实际切换。".into());
    }
    if let Some(hit) = m.self_hit.filter(|n| *n > 0.0) {
        let margin = m.available_life - hit;
        if margin <= 0.0 {
            warnings.push(format!(
                "单次自伤 {:.0}，达到或超过可用生命 {:.0}。先核实承伤方式、抗性和回复，不能直接判定死亡。",
                hit, m.available_life
            ));
        } else {
            warnings.push(format!(
                "仅按可用生命满值扣一次自伤，余 {:.0}。连续使用还要核对层数、触发频率和实际回复。",
                margin
            ));
        }
        if m.energy_shield > 0.0 {
            warnings.push("上述差值未计护盾和特殊承伤分配，不能直接判断是否会倒地。".into());
        }
    } else if row.conditions.skill == "Infernal Step" {
        warnings.push("本次没有可核实的自伤值。请另查奉献之焰层数、火抗、回复与技能触发。".into());
    }
    warnings.push(
        "主技能直击与综合伤害分别列出。有效生命依赖模拟敌人的伤害组合，不能当作单次承伤。".into(),
    );
    warnings
}

fn peak_bytes() -> Option<u64> {
    use windows_sys::Win32::System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: query only this short-lived worker, with the exact C structure.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, size) };
    (ok != 0).then_some(memory.PeakWorkingSetSize as u64)
}

fn calculate(dir: &Path, input: Input) -> Result<Report> {
    let start = Instant::now();
    let snapshot = Snapshot::parse(&input.xml, false)?;
    snapshot.require_ready()?;
    let other = input
        .other
        .as_deref()
        .map(|xml| Snapshot::parse(xml, false))
        .transpose()?;
    let swap = input
        .candidate
        .map(|value| candidate::prepare(&snapshot, other.as_ref(), value))
        .transpose()?;
    let batch = Batch {
        base: Sample {
            xml: &snapshot.xml,
            check: &snapshot.check,
            slot: None,
            mods: &[],
            defences: None,
        },
        change: swap.as_ref().map(|s| Sample {
            xml: &s.modified.xml,
            check: &s.modified.check,
            slot: Some(&s.slot),
            mods: &s.mods,
            defences: Some(&s.defences),
        }),
    };
    let data = serde_json::to_vec(&batch).map_err(|_| FAILED)?;
    if data.len() > LIMIT {
        return Err(FAILED);
    }
    let rows = decode(&host::execute(runtime::verified(dir)?, &data)?)?;
    let (before, after) = match (swap.is_some(), rows.as_slice()) {
        (false, [current]) => (current, None),
        (true, [old, new, restored]) => {
            if old != restored {
                return Err("换回原装备后数值未能复现，已撤回试算结果。");
            }
            if old.conditions != new.conditions {
                return Err(CONFIG);
            }
            (old, Some(new))
        }
        _ => return Err(FAILED),
    };
    if !conditions_ok(&before.conditions, &snapshot) {
        return Err(CONFIG);
    }
    if rows.iter().any(|r| {
        r.metrics.life <= 0.0
            || r.metrics.available_life < 0.0
            || r.metrics.available_life > r.metrics.life
            || r.metrics.energy_shield < 0.0
    }) {
        return Err(FAILED);
    }
    let warnings = details(after.unwrap_or(before), swap.as_ref());
    Ok(Report {
        source: input.source,
        slot: swap.as_ref().map(|s| s.slot.clone()),
        from: swap.as_ref().map(|s| s.original.clone()),
        to: swap.as_ref().map(|s| s.name.clone()),
        conditions: before.conditions.clone(),
        before: before.metrics.clone(),
        after: after.map(|r| r.metrics.clone()),
        warnings,
        elapsed_ms: start.elapsed().as_millis() as u64,
        peak_bytes: peak_bytes(),
    })
}

pub fn worker() -> io::Result<()> {
    let mut data = Vec::new();
    // Reader blocks until the parent assigns the Job and sends a bounded frame.
    io::stdin()
        .lock()
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut data)?;
    if data.is_empty()
        || data.len() > LIMIT
        || !process::limited()
        || std::env::var_os("CAMPFIRE_DATA_DIR").is_none()
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let req: Input = serde_json::from_slice(&data).map_err(|_| io::ErrorKind::InvalidInput)?;
    let result = calculate(&campfire_protocol::directory(), req);
    serde_json::to_writer(io::stdout().lock(), &result)?;
    Ok(())
}

pub(super) fn run(dir: &Path, task: &Task, input: Input) -> std::result::Result<Report, String> {
    let mut command = process::command(&std::env::current_exe().map_err(|_| FAILED)?)?;
    command
        .arg("--builds-worker")
        .env("CAMPFIRE_DATA_DIR", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let data = serde_json::to_vec(&input).map_err(|_| FAILED)?;
    if data.len() > LIMIT {
        return Err(FAILED.into());
    }
    task.check()?;
    task.update("校验文件与构筑", None);
    let mut child = process::Isolated::start(command, process::MEMORY)?;
    let mut stdin = child.process.stdin.take().ok_or(FAILED)?;
    let stdout = child.process.stdout.take().ok_or(FAILED)?;
    let writer = thread::Builder::new()
        .spawn(move || stdin.write_all(&data))
        .map_err(|_| FAILED)?;
    let reader = thread::Builder::new()
        .spawn(move || {
            let mut raw = Vec::new();
            stdout.take(OUTPUT + 1).read_to_end(&mut raw).map(|_| raw)
        })
        .map_err(|_| FAILED)?;
    task.update(
        if input.candidate.is_some() {
            "计算基线、换装和复原"
        } else {
            "计算基线"
        },
        None,
    );
    if !child.wait(task, 35, || {})? {
        return Err(FAILED.into());
    }
    writer.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?;
    let raw = reader.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?;
    task.check()?;
    if raw.len() as u64 > OUTPUT {
        return Err(FAILED.into());
    }
    serde_json::from_slice(&raw).map_err(|_| FAILED)?
}
