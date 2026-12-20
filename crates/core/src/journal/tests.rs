use super::*;
use crate::engine::{Adapter, Engine, Signal};
use crate::poe2::{Poe2, log::Decoder};
use campfire_protocol::{Action::*, Snapshot};

mod checklist;

fn game() -> Engine<Poe2> {
    Engine::new(Poe2)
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
        let ev = d.parse(&s).unwrap();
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
        for r in &a.rewards {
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
    assert_eq!(keys.len(), 17);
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
fn only_explicit_marks_persist_between_processes_and_slots_are_isolated() {
    let path = std::env::temp_dir().join(format!(
        "cf-test-{}-{}.json",
        std::process::id(),
        getrandom::u64().unwrap()
    ));
    let mut e = game();
    e.journal.attach(path.clone());
    visit(&mut e, "G1_2", "克里费尔", 0, true);
    e.update(Mark("wolf:done".into()), 1);
    e.update(Mark("arbitrary:pending".into()), 2);
    e.update(Mark("sun:external".into()), 3);
    assert!(e.update(Profile("2".into()), 4).campaign.marks.is_empty());
    e.update(Mark("letter:pending".into()), 5);
    let txt = fs::read_to_string(&path).unwrap();
    assert!(!txt.contains("克里费尔") && !txt.contains("arbitrary") && !txt.contains("external"));
    let mut e = game();
    e.journal.attach(path.clone());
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
}
