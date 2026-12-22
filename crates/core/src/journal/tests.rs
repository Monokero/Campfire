use super::*;
use crate::engine::{Adapter, Engine, Signal};
use crate::poe2::{Poe2, log::Decoder};
use campfire_protocol::{Action::*, Snapshot};

mod checklist;

fn game() -> Engine<Poe2> {
    Engine::new(Poe2)
}
fn profile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cf-test-{}", getrandom::u64().unwrap()));
    fs::create_dir(&dir).unwrap();
    dir
}
fn visit(e: &mut Engine<Poe2>, id: &str, name: &str, t: u64, live: bool) {
    let mut d = Decoder::default();
    for s in [
        format!(
            "2026/12/20 02:00:00 20123 abc12 [DEBUG Client 6] Generating level 15 area \"{id}\" with seed 12"
        ),
        format!(
            "2026/12/20 02:00:01 21123 abc12 [INFO Client 6] [LOADING SCREEN] ({name}) Duration = 1.1 seconds"
        ),
    ] {
        let ev = d.parse(&s, None).unwrap();
        e.observe(ev.signal, live, t * 1000);
    }
}
fn alerts(s: &Snapshot) -> Vec<&str> {
    s.history
        .iter()
        .filter(|m| m.kind == "alert")
        .map(|m| m.text.as_str())
        .collect()
}

#[test]
fn unique_areas_and_independent_bonuses() {
    let j = Journal::new(Poe2.atlas());
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut keys = HashSet::new();
    let mut gold = [0; 2];
    for a in &j.atlas.maps {
        assert!(names.insert(a.name.clone()) && !a.tip.is_empty() && !a.ids.is_empty());
        for id in &a.ids {
            assert!(ids.insert(id))
        }
        assert!(a.rewards.is_sorted_by_key(|r| r.priority));
        for r in &a.rewards {
            assert_eq!(r.category == "永久", r.priority == Priority::Permanent);
            if let Some(ids) = &r.overlay_ids {
                assert!(!ids.is_empty() && ids.iter().all(|id| a.ids.contains(id)));
            }
            assert!(
                keys.insert(&r.key)
                    && !r.check.is_empty()
                    && r.linked.iter().all(|k| j.item(k).is_some())
                    && !r.ask.is_empty()
                    && !r.hint.is_empty()
                    && !r.answer.is_empty()
            );
            if r.category == "永久" {
                gold[(a.act - 1) as usize] += 1
            }
        }
    }
    assert_eq!(names.len(), 50);
    // Preserve every legacy key, since dropping any of these would make
    // the corresponding user profile unreadable on upgrade.
    for key in [
        "wolf", "hood", "crow", "mist", "lute", "forge", "candle", "risu", "coin", "ascend",
        "queen", "kabala", "sun", "well", "vows", "letter", "sisters",
    ] {
        assert!(j.item(key).is_some(), "missing legacy key {key}");
    }
    for key in ["hunting-ritual", "hunting-dryad"] {
        let (area, gem) = j.item(key).unwrap();
        assert_eq!(area.name, "猎场");
        assert_eq!(gem.category, "宝石");
        assert_eq!(gem.priority, Priority::Recommended);
    }
    assert_eq!(gold, [5, 4]);
}

#[test]
fn historical_or_mismatched_area_never_queues_a_prompt() {
    let mut e = game();
    visit(&mut e, "G1_12", "茂棘深林", 0, false);
    assert!(e.update(State, 1).campaign.visited.is_empty());
    visit(&mut e, "G1_11", "茂棘深林", 2, true);
    visit(&mut e, "G1_town", "克里费尔营地", 3, true);
    let s = e.update(State, 15);
    assert_eq!(s.campaign.visited, ["克里费尔营地"]);
    assert!(alerts(&s).is_empty());
}

#[test]
fn question_on_caravan_arrival_no_auto_completion_no_repeat() {
    let mut e = game();
    visit(&mut e, "G2_4_1", "克斯", 0, true);
    e.observe(
        Signal::Fact {
            kind: "passive_grant",
            text: "获得天赋点数 × 2".into(),
        },
        true,
        2000,
    );
    let s = e.update(State, 19);
    assert_eq!(s.campaign.next, "queen");
    assert!(s.campaign.marks.is_empty() && alerts(&s).is_empty());
    visit(&mut e, "G2_town", "阿杜拉的商队", 20, true);
    assert_eq!(e.update(State, 27).waiting, Some(1));
    let s = e.update(State, 28);
    assert!(alerts(&s)[0].contains("女王") && alerts(&s)[0].contains('？'));
    assert_eq!(s.campaign.focus, "queen");
    assert!(s.campaign.marks.is_empty());
    visit(&mut e, "G2_4_1", "克斯", 400, true);
    visit(&mut e, "G2_town", "阿杜拉的商队", 409, true);
    assert_eq!(alerts(&e.update(State, 424)).len(), 1);
}
#[test]
fn explicit_marks_cancel_and_linked_relics_never_complete_each_other() {
    let mut e = game();
    visit(&mut e, "G2_4_1", "克斯", 1, true);
    visit(&mut e, "G2_town", "阿杜拉的商队", 3, true);
    let s = e.update(Mark("queen:done".into()), 9);
    assert!(s.waiting.is_none() && !s.campaign.marks.contains_key("kabala"));
    e.update(Mark("kabala:done".into()), 10);
    let s = e.update(Mark("sun:done".into()), 11);
    assert!(!s.campaign.marks.contains_key("vows"));
    assert!(alerts(&s).is_empty());
    let s = e.update(Mark("vows:pending".into()), 12);
    assert!(alerts(&s)[0].contains("远古誓言"));
}
#[test]
fn leaving_quiet_opt_out_skip_and_expiry_suppress_unknowns() {
    for action in [
        Explore,
        Quiet,
        Mute,
        AutoCheck(false),
        Mark("mist:skipped".into()),
    ] {
        let mut e = game();
        visit(&mut e, "G1_12", "茂棘深林", 1, true);
        visit(&mut e, "G1_town", "克里费尔营地", 2, true);
        e.update(action, 9);
        assert!(alerts(&e.update(State, 12)).is_empty())
    }
    let mut e = game();
    visit(&mut e, "G1_12", "茂棘深林", 1, true);
    visit(&mut e, "G1_town", "克里费尔营地", 1801, true);
    assert!(alerts(&e.update(State, 1810)).is_empty());
}
#[test]
fn dialogue_handles_similar_names_and_ambiguous_acknowledgements() {
    let mut e = game();
    for (q, want) in [
        ("德莎尔的高塔有什么奖励？", "格鲁坎"),
        ("泥穴有什么奖励", "暴噬虫"),
        ("第二章永久奖励", "4项"),
        ("克斯有什么容易漏的", "卡芭菈部族遗物"),
    ] {
        assert!(
            e.update(Say(q.into()), 0)
                .history
                .last()
                .unwrap()
                .text
                .contains(want)
        )
    }
    assert!(e.update(Say("我拿了".into()), 1).campaign.marks.is_empty());
    e.update(Clue("lute".into()), 2);
    assert!(
        e.update(More, 3)
            .history
            .last()
            .unwrap()
            .text
            .contains("小屋")
    );
    assert!(
        e.update(Answer, 4)
            .history
            .last()
            .unwrap()
            .text
            .contains("专精之书")
    );
    assert_eq!(
        e.update(Say("拿了".into()), 5).campaign.marks["lute"],
        "done"
    )
}

#[test]
fn hunting_questions_resolve_gems_by_name_level_or_kind_without_guessing() {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G1_11", "猎场", 0, true);
    e.journal.configure_checklist(OverlayPriorities {
        recommended: false,
        ..Default::default()
    });
    for (q, key, expected) in [
        ("猎场哪里拿4级宝石？", "hunting-ritual", "驱灵祭坛"),
        ("驱灵祭坛", "hunting-ritual", "4级未切割的技能宝石"),
        ("猎场的四级技能宝石", "hunting-ritual", "驱灵祭坛"),
        ("4 级宝石在哪拿", "hunting-ritual", "驱灵祭坛"),
        ("树精法阵", "hunting-dryad", "1级未切割的辅助宝石"),
        ("猎场哪里拿辅助石", "hunting-dryad", "树精法阵"),
        ("猎场永久奖励", "crow", "悬铃巨鸦"),
        ("猎场有什么推荐", "hunting-ritual", "树精法阵"),
    ] {
        let s = e.update(Say(q.into()), 1);
        assert_eq!(s.campaign.focus, key, "{q}");
        let text = &s.history.last().unwrap().text;
        assert!(text.contains(expected), "{q} -> {text}");
    }
    for question in ["猎场有什么宝石？", "驱灵祭坛和树精法阵分别给什么？"] {
        let s = e.update(Say(question.into()), 2);
        let reply = &s.history.last().unwrap().text;
        assert!(
            reply.contains("驱灵祭坛") && reply.contains("树精法阵") && !reply.contains("巨鸦")
        );
        assert!(e.update(Say("我拿了".into()), 2).campaign.marks.is_empty());
    }
    let s = e.update(Say("猎场有4级辅助宝石吗".into()), 4);
    assert!(s.campaign.focus.is_empty() && s.history.last().unwrap().text.contains("没查到"));
    assert!(
        e.journal
            .query("什么技能宝石适合我的角色？", 4001)
            .is_none()
    );
    e.update(Say("驱灵祭坛给个提示".into()), 5);
    assert!(
        e.update(More, 6)
            .history
            .last()
            .unwrap()
            .text
            .contains("圈内")
    );
    assert!(
        e.update(Answer, 7)
            .history
            .last()
            .unwrap()
            .text
            .contains("4级")
    );
    let s = e.update(Say("我拿了".into()), 8);
    assert_eq!(s.campaign.marks.len(), 1);
    assert_eq!(s.campaign.marks["hunting-ritual"], "done");
    assert_eq!(s.campaign.next, "crow");
}

#[test]
fn only_explicit_marks_persist_between_processes_and_slots_are_isolated() {
    let dir = profile_dir();
    let path = dir.join("poe2-progress-v3.json");
    let mut e = game();
    e.journal.attach_profiles(&dir);
    visit(&mut e, "G1_2", "克里费尔", 0, true);
    e.update(Mark("wolf:done".into()), 1);
    e.update(Mark("arbitrary:pending".into()), 2);
    e.update(Mark("sun:external".into()), 3);
    assert!(e.update(Profile("2".into()), 4).campaign.marks.is_empty());
    e.update(Mark("letter:pending".into()), 5);
    let txt = fs::read_to_string(&path).unwrap();
    assert!(!txt.contains("克里费尔") && !txt.contains("arbitrary") && !txt.contains("external"));
    let mut e = game();
    e.journal.attach_profiles(&dir);
    let s = e.update(State, 0);
    assert_eq!(s.campaign.profile, 2);
    assert_eq!(s.campaign.marks["letter"], "pending");
    assert!(s.campaign.next.is_empty() && s.campaign.visited.is_empty());
    assert_eq!(
        e.update(Profile("1".into()), 1).campaign.marks["wolf"],
        "done"
    );
    assert_eq!(e.update(Reset, 2).campaign.marks.len(), 1);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn newer_marks_fork_all_profiles_only_on_change_and_leave_legacy_bytes_untouched() {
    let dir = profile_dir();
    let legacy = dir.join("poe2-progress-v1.json");
    let current = dir.join("poe2-progress-v3.json");
    let data = br#"{"profile":2,"auto_check":false,"slots":[{"crow":"done"},{"well":"pending"},{"vows":"skipped"}]}"#;
    fs::write(&legacy, data).unwrap();
    let mut e = game();
    e.journal.attach_profiles(&dir);
    assert!(!e.journal.save_error && !e.journal.save.auto_check);
    assert_eq!(e.journal.save.profile, 2);
    assert_eq!(e.journal.status("well"), "pending");
    visit(&mut e, "G1_11", "猎场", 0, true);
    e.update(AutoCheck(false), 1);
    e.update(Mark("well:pending".into()), 2);
    assert!(!current.exists());
    e.update(Mark("hunting-ritual:done".into()), 3);
    assert_eq!(fs::read(&legacy).unwrap(), data);
    assert!(current.is_file());
    let mut reopened = game();
    reopened.journal.attach_profiles(&dir);
    let save = &reopened.journal.save;
    assert_eq!(save.profile, 2);
    assert!(!save.auto_check);
    assert_eq!(save.slots[0]["crow"], "done");
    assert_eq!(save.slots[1]["well"], "pending");
    assert_eq!(save.slots[1]["hunting-ritual"], "done");
    assert_eq!(save.slots[2]["vows"], "skipped");
    assert!(reopened.journal.candidate(4).is_none());
    for damaged in [
        "",
        "bad data",
        r#"{"profile":2,"auto_check":true,"slots":[{},{},{"unknown":"done"}]}"#,
    ] {
        fs::write(&current, damaged).unwrap();
        let mut reopened = game();
        reopened.journal.attach_profiles(&dir);
        assert!(reopened.journal.save_error);
        assert_eq!(reopened.journal.status("well"), "unsure");
        reopened.update(Mark("hunting-dryad:done".into()), 0);
        assert_eq!(fs::read_to_string(&current).unwrap(), damaged);
        assert_eq!(fs::read(&legacy).unwrap(), data);
    }
    fs::remove_file(&current).unwrap();
    fs::write(&legacy, "broken").unwrap();
    let mut reopened = game();
    reopened.journal.attach_profiles(&dir);
    assert!(
        reopened
            .update(Mark("crow:done".into()), 0)
            .campaign
            .save_error
    );
    assert!(!current.exists());
    assert_eq!(fs::read_to_string(&legacy).unwrap(), "broken");
    fs::remove_file(&legacy).unwrap();
    fs::remove_dir(dir).unwrap();
}
