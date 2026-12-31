use super::*;
use base64::{
    Engine,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use campfire_protocol::builds::{Candidate, INPUT_LIMIT, Plan, Stage};
use flate2::{Compression, write::ZlibEncoder};
use std::io::{BufRead, Write};

const A: &str = "11111111111111111111111111111111";
const B: &str = "22222222222222222222222222222222";
const C: &str = "33333333333333333333333333333333";
const SCOPE: &str = "synthetic:1:1:0";
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
 <Build className="Duelist" ascendClassName="Master at Arms" level="85" mainSocketGroup="1" targetVersion="0_1">
  <PlayerStat stat="Life" value="999999"/>
 </Build>
 <Notes>private note</Notes>
 <Import accountName="never import" />
 <Items activeItemSet="2">
  <Item id="1">
Rarity: RARE
Ash &amp; Ember
Ruby Ring
Item Level: 82
Implicits: 1
+23% to Fire Resistance
+48 to maximum Life
  </Item>
  <ItemSet id="1" title="unused"><Slot name="Ring 1" itemId="1"/></ItemSet>
  <ItemSet id="2"><Slot name="Ring 1" itemId="1" itemPbURL="https://example.invalid/" note="private"/></ItemSet>
 </Items>
 <Tree activeSpec="2">
  <Spec treeVersion="1_0" classId="3" ascendClassId="1" nodes="9"/>
  <Spec treeVersion="1_0" classId="3" ascendClassId="1" nodes="1,2,3"/>
 </Tree>
 <Skills activeSkillSet="2">
  <SkillSet id="1"><Skill><Gem nameSpec="Wrong"/></Skill></SkillSet>
  <SkillSet id="2"><Skill><Gem nameSpec="Infernal Step" skillId="InfernalStepPlayer"/></Skill></SkillSet>
 </Skills>
 <Config activeConfigSet="1"><ConfigSet id="1"><Input name="enemyIsBoss" string="Pinnacle"/></ConfigSet></Config>
</PathOfBuilding2>"#;

fn route() -> Plan {
    Plan {
        title: "试验路线".into(),
        skill: "火闪打".into(),
        link: "https://example.org/run".into(),
        notes: "这份记录只属于本角色".into(),
        budget: "2 神圣石".into(),
        stages: vec![
            Stage {
                phase: "过渡".into(),
                level: Some(65),
                node: "先点天赋甲".into(),
                attributes: vec!["火抗 75%".into(), "生命".into()],
                condition: "确认力量".into(),
                ..Stage::default()
            },
            Stage {
                phase: "成型".into(),
                level: Some(85),
                node: "天赋乙".into(),
                upgrade: "换手套".into(),
                ..Stage::default()
            },
        ],
        ..Plan::default()
    }
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
        fs::create_dir_all(&root).unwrap();
        let path = root
            .canonicalize()
            .unwrap()
            .join(format!("builds-test-{}", new_id().unwrap()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("builds-test-")
        {
            for entry in fs::read_dir(&self.0).unwrap().flatten() {
                if entry.file_type().unwrap().is_file() {
                    let _ = fs::remove_file(entry.path());
                }
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
}

fn encode(data: &str, pad: bool) -> String {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(data.as_bytes()).unwrap();
    let bytes = z.finish().unwrap();
    if pad {
        URL_SAFE.encode(bytes)
    } else {
        URL_SAFE_NO_PAD.encode(bytes)
    }
}

fn sample(source: Source, remember: bool) -> Operation {
    Operation::Import {
        source,
        text: XML.into(),
        remember,
    }
}

#[test]
fn import_code_and_xml_match_without_stale_stats_or_import_history() {
    let item = Snapshot::parse(XML, false).unwrap();
    assert_eq!(item.info.level, 85);
    assert_eq!(item.info.passives, 3);
    assert_eq!(item.info.skill, "Infernal Step");
    assert_eq!(item.info.slots[0].name, "Ash & Ember");
    assert_eq!(item.info.slots[0].base, "Ruby Ring");
    assert_eq!(item.check.active_items, 2);
    assert_eq!(item.check.active_config, 1);
    assert_eq!(item.check.active_skills, 2);
    item.require_ready().unwrap();
    for key in ["999999", "private", "never import", "https://", "unused"] {
        assert!(!item.xml.contains(key))
    }
    let canonical = Snapshot::parse(&item.xml, false).unwrap();
    assert_eq!(item.xml, canonical.xml);
    for pad in [true, false] {
        assert_eq!(
            item.xml,
            Snapshot::parse(&encode(XML, pad), false).unwrap().xml
        );
    }
}

#[test]
fn wrong_version_and_custom_adjustments_preview_only() {
    for text in [
        XML.replace("1_0","9_0"), XML.replace("0_1","9_9"), XML.replace("Infernal Step",""),
        XML.replace("</ConfigSet>",r#"<CustomModifierBlock enabled="true">+1 to Strength</CustomModifierBlock></ConfigSet>"#),
    ]{
        let s=Snapshot::parse(&text,false).unwrap(); assert!(s.require_ready().is_err());
    }
}

#[test]
fn rejects_malformed_documents_bombs_scripts_and_cross_protocol_commands() {
    let mut bytes = URL_SAFE.decode(encode(XML, true)).unwrap();
    bytes.extend_from_slice(&[0, 0]);
    let valid = encode(XML, false);
    let malicious = vec![
        "https://example.invalid/".into(),
        "C:\\test.xml".into(),
        "<PathOfBuilding/>".into(),
        XML.replace("level=\"85\"", "level=\"101\""),
        XML.replace("level=\"85\"", "level=\"1\" level=\"3\""),
        XML.replace("<Build ", r#"<!DOCTYPE x SYSTEM "file:///never"><Build "#),
        XML.replace("Ash &amp; Ember", "&unknown;"),
        XML.replace("Ash &amp; Ember", "&#0;"),
        XML.replace("<Build ", "<?outside?><Build "),
        XML.replace("</Items>", "<Lua>print(1)</Lua></Items>"),
        XML.replace("itemId=\"1\"", "itemId=\"77\""),
        XML.replace("1,2,3", "1,2,1"),
        XML.replace("Duelist", "duel\0ist"),
        XML.replace("Duelist", "https://example.invalid"),
        valid[..valid.len() - 3].into(),
        URL_SAFE.encode(bytes),
        encode(&"x".repeat(INPUT_LIMIT + 1), false),
        "x".repeat(INPUT_LIMIT + 1),
        "<PathOfBuilding2>".repeat(50),
        format!(
            "<PathOfBuilding2>{}</PathOfBuilding2>",
            "<Tree/>".repeat(12001)
        ),
    ];
    for (i, text) in malicious.into_iter().enumerate() {
        assert!(Snapshot::parse(&text, false).is_err(), "case {i}")
    }
    for raw in [
        r#"{"type":"install","version":"0.28.0","url":"https://example.org"}"#,
        r#"{"type":"run","source":"target","lua":"return 1"}"#,
        r#"{"type":"save","profile":"1"}"#,
        r#"{"type":"import","source":"target","text":"test","remember":false,"path":"x"}"#,
    ] {
        assert!(serde_json::from_str::<Operation>(raw).is_err())
    }
}

#[test]
fn same_slot_does_not_mutate_original_or_other_sets() {
    let original = Snapshot::parse(XML, false).unwrap();
    let other = Snapshot::parse(
        &XML.replace("Ash &amp; Ember", "Quartz")
            .replace("+48 to", "+93 to"),
        false,
    )
    .unwrap();
    let swap = candidate::prepare(
        &original,
        Some(&other),
        Candidate::Other {
            slot: "Ring 1".into(),
        },
    )
    .unwrap();
    let first = original.equipped("Ring 1").unwrap();
    assert!(first.text.contains("+48 to"));
    assert!(
        swap.modified
            .equipped("Ring 1")
            .unwrap()
            .text
            .contains("+93 to")
    );
    assert_eq!(swap.modified.check.active_items, 2);
    let old = Snapshot::parse(
        &swap
            .modified
            .xml
            .replace("activeItemSet=\"2\"", "activeItemSet=\"1\""),
        false,
    )
    .unwrap();
    assert_eq!(first.text, old.equipped("Ring 1").unwrap().text);
    for wrong in ["Ring 2", "Weapon 1", "../../", "Boots"] {
        assert!(
            candidate::prepare(
                &original,
                Some(&other),
                Candidate::Other { slot: wrong.into() }
            )
            .is_err()
        );
    }
}

#[test]
fn real_pob2_legacy_mod_ranges_preserved_only_on_known_fixed_lines() {
    let original = Snapshot::parse(XML, false).unwrap();
    let with_ranges = |tag: &str| {
        XML.replace("Ash &amp; Ember", "Ash Ember")
            .replace("</Item>", &format!("{tag}</Item>"))
    };
    let trial = |tag: &str| {
        let other = Snapshot::parse(&with_ranges(tag), false)?;
        candidate::prepare(
            &original,
            Some(&other),
            Candidate::Other {
                slot: "Ring 1".into(),
            },
        )
    };
    let value = trial(r#"<ModRange id="1" range="0.5"/><ModRange id="2" range="0.5"/>"#).unwrap();
    let item = value.modified.equipped("Ring 1").unwrap();
    assert_eq!(item.children.len(), 2);
    assert_eq!(item.children[1].value("range"), "0.5");
    for bad in [
        r#"<ModRange id="0" range="0.5"/>"#,
        r#"<ModRange id="3" range="0.5"/>"#,
        r#"<ModRange id="1" range="nan"/>"#,
        r#"<ModRange id="1" range="1.2"/>"#,
        r#"<ModRange id="1" range="0.5"/><ModRange id="1" range="0.5"/>"#,
        r#"<ModRange id="1" range="0.5" custom="new"/>"#,
    ] {
        assert!(trial(bad).is_err());
    }
}

#[test]
fn never_writes_without_a_validated_non_slot_identity() {
    let dir = Temp::new();
    let mut store = Store::new(&dir.0);
    for invalid in [
        "1",
        "guest",
        "00112233445566778899AABBCCDDEEFF",
        "/../../0000000000000000000000000",
    ] {
        assert!(Owner::parse(invalid).is_none())
    }
    store.sync(SCOPE, None, Some(80));
    assert!(store.state().level.is_none());
    assert!(
        store
            .apply(SCOPE, Operation::Save { plan: route() })
            .is_err()
    );
    assert!(store.apply(SCOPE, sample(Source::Current, true)).is_err());
    assert!(
        store
            .apply(SCOPE, Operation::Level { level: Some(25) })
            .is_err()
    );
    assert!(
        store
            .apply(SCOPE, sample(Source::Current, false))
            .unwrap()
            .current
            .is_some()
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    store.tick(Instant::now() + TTL);
    assert!(store.state().current.is_none());
}

#[test]
fn stable_roles_scope_restart_reuse_and_dpapi_tamper() {
    let dir = Temp::new();
    let mut store = Store::new(&dir.0);
    let a = Owner::parse(A).unwrap();
    let b = Owner::parse(B).unwrap();
    let save = || Operation::Save { plan: route() };
    store.sync(SCOPE, Some(a.clone()), Some(55));
    let alpha = store.apply(SCOPE, save()).unwrap();
    let id = alpha.active.unwrap();
    assert!(alpha.next.unwrap().contains("目标 65 级"));
    store
        .apply(
            SCOPE,
            Operation::Progress {
                id: id.clone(),
                done: 1,
            },
        )
        .unwrap();
    store.apply(SCOPE, sample(Source::Current, true)).unwrap();
    store.apply(SCOPE, sample(Source::Target, false)).unwrap();
    let bytes = fs::read(
        fs::read_dir(&dir.0)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path(),
    )
    .unwrap();
    for needle in ["试验路线", "PathOfBuilding2", "Duelist", "火抗"] {
        assert!(!String::from_utf8_lossy(&bytes).contains(needle));
    }
    assert!(b.load(&dir.0).unwrap().plans.is_empty());
    store.sync("two:1:3:1", Some(b.clone()), None);
    assert!(store.apply(SCOPE, Operation::Purge).is_err());
    assert!(store.state().current.is_none() && store.state().next.is_none());
    let beta = store.apply("two:1:3:1", save()).unwrap();
    assert!(beta.next.unwrap().contains("等级待核"));
    assert_ne!(beta.active.as_ref(), Some(&id));
    drop(store);
    let mut store = Store::new(&dir.0);
    store.sync(SCOPE, Some(a.clone()), Some(85));
    let state = store.state();
    assert!(state.next.unwrap().contains("天赋乙"));
    assert!(state.current.unwrap().remembered && state.target.is_none());
    store.apply(SCOPE, Operation::Select { id: None }).unwrap();
    assert!(store.state().next.is_none());
    store
        .apply(
            SCOPE,
            Operation::Select {
                id: Some(id.clone()),
            },
        )
        .unwrap();
    store.apply(SCOPE, Operation::Delete { id }).unwrap();
    assert!(store.state().next.is_none() && store.state().current.is_some());
    store.forget(&a).unwrap();
    store.forget(&a).unwrap();
    store.sync(SCOPE, Owner::parse(C), None);
    assert!(store.state().plans.is_empty() && store.state().current.is_none());
    let remaining = fs::read_dir(&dir.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(&remaining, &bytes).unwrap();
    store.sync("other", Some(b), None);
    assert!(store.state().storage_error);
    assert!(store.apply("other", save()).is_err());
    assert_eq!(fs::read(&remaining).unwrap(), bytes);
    store.apply("other", Operation::Purge).unwrap();
    assert!(!remaining.exists() && !store.state().storage_error);
}

#[test]
fn voice_hints_require_correct_owner_and_stage_and_keep_exact_values() {
    let dir = Temp::new();
    let controller = Controller::new(&dir.0);
    controller.sync(SCOPE, Some(A), None);
    let mut plan = route();
    plan.stages[0].node = "大".repeat(28);
    plan.stages[0].attributes = vec![
        "力量目标12345678".into(),
        "火焰抗性 75%".into(),
        "生命 12345".into(),
    ];
    let state = controller
        .store
        .lock()
        .unwrap()
        .apply(SCOPE, Operation::Save { plan })
        .unwrap();
    let text = controller.next_hint(SCOPE).unwrap();
    assert!(text.chars().count() <= 80 && text.lines().count() <= 2 && text.contains("等级待核"));
    for a in &state.plans[0].stages[0].attributes {
        assert!(text.contains(a))
    }
    assert!(
        controller
            .attributes_hint(SCOPE)
            .unwrap()
            .contains("共 3 项")
    );
    assert!(controller.next_hint("old").is_none());
    controller
        .store
        .lock()
        .unwrap()
        .apply(
            SCOPE,
            Operation::Progress {
                id: state.active.unwrap(),
                done: 1,
            },
        )
        .unwrap();
    assert!(controller.attributes_hint(SCOPE).is_none());
    controller.sync("new", Some(B), None);
    assert!(controller.next_hint("new").is_none());
    controller.forget(A).unwrap();
    controller.sync(SCOPE, Some(A), Some(33));
    assert!(controller.next_hint(SCOPE).is_none());
}

#[test]
fn invalid_route_cannot_overwrite_an_existing_plan() {
    let mut original = Book::default();
    original.save(route()).unwrap();
    let mut bad = original.plans[0].clone();
    bad.stages[0].attributes = vec!["a".into(), "b".into(), "c".into(), "d".into()];
    assert!(original.save(bad).is_err());
    for link in [
        "file:///etc",
        "javascript:alert(1)",
        "https://account@example.org",
        "https://x/strange",
    ] {
        let mut bad = original.plans[0].clone();
        bad.link = link.into();
        assert!(original.save(bad).is_err());
    }
    let mut bad = original.plans[0].clone();
    bad.notes = "sk-test-should-not-be-accepted".into();
    assert!(original.save(bad).is_err());
    assert_eq!(original.plans[0].title, "试验路线");
    assert_eq!(
        original.attributes().unwrap(),
        "阶段目标 · 共 2 项\n火抗 75% · 生命"
    );
}

#[test]
fn cancelled_and_stale_jobs_never_publish_and_offline_is_fail_closed() {
    let dir = Temp::new();
    let mut store = Store::new(&dir.0);
    store.sync(SCOPE, Owner::parse(A), None);
    store
        .start(true, |task, _| {
            while task.check().is_ok() {
                thread::yield_now()
            }
            Err("旧任务不可见".to_owned())
        })
        .unwrap();
    store.sync("later", Owner::parse(B), None);
    for _ in 0..100 {
        store.tick(Instant::now());
        if store.job.is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(store.job.is_none() && store.problem.is_none() && store.report.is_none());
    let offline = dir.0.join("bd-offline");
    fs::create_dir(&offline).unwrap();
    assert!(runtime::install(&dir.0, &Task::new("test").unwrap(), true).is_err());
    assert!(!runtime::installed(&dir.0));
    fs::remove_dir(offline).unwrap();
    assert!(
        store
            .apply(
                "later",
                Operation::Install {
                    version: "bad".into(),
                    offline: false
                }
            )
            .is_err()
    );
    assert!(store.job.is_none());
}

#[test]
fn advisor_handoff_is_single_use_scoped_short_and_expiring() {
    use campfire_protocol::builds::QuestionKind;
    let dir = Temp::new();
    let controller = Controller::new(&dir.0);
    let op = || Operation::Question {
        kind: QuestionKind::Route,
    };
    let apply = |op| controller.store.lock().unwrap().apply(SCOPE, op);
    let issue = || apply(op()).unwrap().ticket.unwrap();
    controller.sync(SCOPE, None, None);
    assert!(apply(op()).is_err());
    controller.sync(SCOPE, Some(A), Some(50));
    assert!(apply(op()).is_err());
    let mut plan = route();
    plan.stages[0].attributes.push("生命地址3".into());
    apply(Operation::Save { plan }).unwrap();
    let first = issue();
    assert_eq!(first.len(), 24);
    assert!(apply(Operation::Status).unwrap().ticket.is_none());
    assert!(controller.claim_question("new:2:2:0", &first).is_err());
    assert!(controller.claim_question(SCOPE, "bad").is_err());
    let text = controller.claim_question(SCOPE, &first).unwrap();
    assert!(controller.claim_question(SCOPE, &first).is_err());
    for phrase in [
        "火抗 75%",
        "生命",
        "目标 65 级",
        "已核对 50 级",
        "火闪打",
        "部分属性未识别",
    ] {
        assert!(text.contains(phrase))
    }
    for phrase in [
        "乙",
        "先点天赋甲",
        "确认力量",
        "试验路线",
        "example",
        "生命地址",
        "这份记录",
        "神圣石",
    ] {
        assert!(!text.contains(phrase))
    }
    assert!(text.chars().count() <= 300);
    let ticket = issue();
    controller
        .store
        .lock()
        .unwrap()
        .tick(Instant::now() + Duration::from_secs(120));
    assert!(controller.claim_question(SCOPE, &ticket).is_err());
    let ticket = issue();
    controller.sync(SCOPE, Some(A), Some(55));
    assert!(controller.claim_question(SCOPE, &ticket).is_err());
    let ticket = issue();
    apply(Operation::Level { level: Some(65) }).unwrap();
    assert!(controller.claim_question(SCOPE, &ticket).is_err());
    let ticket = issue();
    controller.sync(SCOPE, Some(B), Some(55));
    assert!(controller.claim_question(SCOPE, &ticket).is_err());
    controller.sync(SCOPE, Some(A), Some(55));
    let ticket = issue();
    controller.sync("next:1:1:0", Some(A), Some(55));
    assert!(controller.claim_question("next:1:1:0", &ticket).is_err());
    assert!(controller.claim_question(SCOPE, &ticket).is_err());
}

#[test]
fn advisor_report_omits_untrusted_strings_and_preserves_boundaries() {
    use campfire_protocol::builds::QuestionKind;
    let dir = Temp::new();
    let mut store = Store::new(&dir.0);
    store.sync(SCOPE, Owner::parse(A), None);
    let op = || Operation::Question {
        kind: QuestionKind::Report,
    };
    assert!(store.apply(SCOPE, op()).is_err());
    let before = serde_json::json!({"life":1216,"availableLife":1216,"energyShield":0,"totalDps":761.06081681437,"fireResist":-37,
        "coldResist":0,"lightningResist":0,"chaosResist":0,"selfHit":1644,"strength":62,"dexterity":44,"intelligence":12});
    let mut after = before.clone();
    for (field, num) in [
        ("life", 1197.),
        ("availableLife", 1197.),
        ("totalDps", 818.87068896028),
        ("fireResist", -30.),
        ("selfHit", 1560.),
    ] {
        after[field] = serde_json::json!(num);
    }
    store.report = Some(serde_json::from_value(serde_json::json!({
      "source":"current","slot":"Ring 1","before":before,"after":after,
      "from":"秘密","to":"秘密","warnings":["秘密"],"elapsedMs":1000,
      "conditions":{"version":"秘密","tree":"秘密","class":"秘密","ascendancy":"秘密","level":85,"skill":"Infernal Step","skillId":"秘密",
         "boss":"Pinnacle","monsterLevel":82,"weaponSet":1,"weapon1":"秘密","weapon2":"秘密","dual":true,"oroLimited":true,"flames":3}
    })).unwrap());
    assert!(store.apply(SCOPE, op()).unwrap().ticket.is_some());
    let text = &store.question.as_ref().unwrap().text;
    assert!(text.chars().count() <= 300 && !text.contains("秘密"));
    for phrase in [
        "本人快照",
        "戒指 1",
        "双持",
        "不计嵌珠和自动得球，不能代表实战续航",
        "奉献之焰 3 层",
        "1216→1197",
        "761.06→818.87",
        "1644→1560",
        "不能判断死亡",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    let report = store.report.as_mut().unwrap();
    report.source = Source::Target;
    report.conditions.skill = "秘密".into();
    report.conditions.boss = "秘密".into();
    report.slot = Some("秘密".into());
    store.apply(SCOPE, op()).unwrap();
    let text = &store.question.as_ref().unwrap().text;
    assert!(text.contains("目标快照") && !text.contains("秘密"));
}

/// Optional headless harness. Compiled only in the Rust test executable,
/// creates a private, disposable controller with synthetic identity A and no
/// access to the real journal. The desktop adapter replaces this after merge.
#[test]
#[ignore = "started only by scripts/builds-workbench.cjs"]
fn ui_fixture() {
    let scope = std::env::var("BD_SYNTHETIC_SCOPE").unwrap();
    assert!(valid_scope(&scope));
    let dir = Temp::new();
    let controller = Controller::new(&dir.0);
    controller.sync(&scope, Some(A), Some(72));
    println!("BD_TMP={}", dir.0.to_string_lossy());
    io::stdout().flush().unwrap();
    for line in io::stdin().lock().lines() {
        match line.unwrap().as_str() {
            "A" => controller.sync(&scope, Some(A), Some(72)),
            "B" => controller.sync(&scope, Some(B), None),
            "EXIT" => break,
            _ => panic!("unknown synthetic input"),
        }
        println!("BD_READY");
        io::stdout().flush().unwrap();
    }
}
