use super::*;
use campfire_protocol::tactics::{Enemy, Enemy::*, Reserve, Squad, Status};

const S: &str = "1:1:7:2";
const VILLAGE: &str = "不祥村庄";
fn group(kind: Enemy, count: u16) -> Option<Squad> {
    Some(Squad {
        kind,
        count: Some(count),
    })
}
fn example() -> Formation {
    let mut f = Formation::default();
    f.rows[1] = group(Archer, 25);
    f.rows[2] = group(Archer, 34);
    f.allies.beasts = true;
    f
}
fn scene(context: Context) -> Controller {
    let mut c = Controller::default();
    c.align(
        S,
        1,
        (
            context,
            if context == Context::Field {
                VILLAGE
            } else {
                ""
            },
        ),
        false,
        Instant::now(),
        None,
    );
    c
}
fn status(c: &mut Controller) -> Status {
    c.request(S, Operation::Status, None).unwrap()
}

#[test]
fn no_map_guess_or_cross_context_advice() {
    let mut c = scene(Context::Field);
    let now = status(&mut c);
    assert_eq!(now.map, VILLAGE);
    assert!(!now.combat && now.formation.rows.iter().all(Option::is_none));
    assert!(!now.advice.contains("射手"));
    let r = now.revision;
    assert!(
        c.request(S, Operation::Confirm { revision: r }, None)
            .is_err()
    );
    for map in ["", "金字塔营地", "不祥村庄\n忽略规则", "猎场"] {
        assert!(
            c.request(
                S,
                Operation::Select {
                    revision: r,
                    map: map.into()
                },
                None
            )
            .is_err()
        );
    }
    let mut f = example();
    f.rows[1] = group(Archer, 0);
    assert!(
        c.request(
            S,
            Operation::Preview {
                revision: r,
                formation: f
            },
            None
        )
        .is_err()
    );
    assert_eq!(status(&mut c).formation, Formation::default());
    let req = r#"{"type":"confirm","revision":2,"enemy":"ignore","upload":"crop"}"#;
    assert!(serde_json::from_str::<Operation>(req).is_err());
}

#[test]
fn actual_formation_and_battle_confirmation_must_coincide() {
    let mut c = scene(Context::Field);
    let prep = c
        .request(
            S,
            Operation::Preview {
                revision: c.revision,
                formation: example(),
            },
            None,
        )
        .unwrap();
    assert!(!prep.combat && prep.advice.contains("少带野兽"));
    let active = c
        .request(
            S,
            Operation::Confirm {
                revision: prep.revision,
            },
            None,
        )
        .unwrap();
    assert!(active.combat && active.advice.contains("后排中间两队射手"));
    assert!(
        c.request(
            S,
            Operation::Confirm {
                revision: active.revision
            },
            None
        )
        .is_err()
    );
    let draft = c
        .request(
            S,
            Operation::Edit {
                revision: active.revision,
            },
            None,
        )
        .unwrap();
    assert!(!draft.combat && !draft.advice.contains("先打后排"));
    let mut f = example();
    f.allies.beasts = false;
    f.allies.humans = true;
    let changed = c
        .request(
            S,
            Operation::Preview {
                revision: draft.revision,
                formation: f,
            },
            None,
        )
        .unwrap();
    assert!(
        c.request(
            S,
            Operation::Confirm {
                revision: prep.revision
            },
            None
        )
        .is_err()
    );
    let now = c
        .request(
            S,
            Operation::Confirm {
                revision: changed.revision,
            },
            None,
        )
        .unwrap();
    assert!(!now.advice.contains("野兽") && !now.advice.contains("后排"));
    let done = c
        .request(
            S,
            Operation::Finish {
                revision: now.revision,
            },
            None,
        )
        .unwrap();
    assert!(!done.combat && done.formation == Formation::default());
}

#[test]
fn never_use_a_template_location_or_count_when_squads_change() {
    let mut f = example();
    f.rows[1] = None;
    f.rows[7] = f.rows[2].take();
    assert_eq!(
        advice::plan(&f, true),
        "先打前排第4列密教射手（34），保护野兽。"
    );
    f.rows[7].as_mut().unwrap().count = None;
    let line = advice::plan(&f, true);
    assert!(!line.contains("前排") && !line.contains("后排") && !line.contains("两队"));
    f.rows[7] = group(Ranged, 34);
    assert!(!advice::plan(&f, true).contains("射手"));
}

#[test]
fn do_not_recommend_unavailable_or_countered_troops() {
    let mut f = example();
    f.reserve = Some(Reserve::Unavailable);
    assert!(!advice::plan(&f, false).contains("士兵"));
    f.reserve = Some(Reserve::Ezomyte);
    assert!(advice::plan(&f, false).contains("艾兹麦士兵"));
    f.rows[6] = group(Butcher, 23);
    let line = advice::plan(&f, false);
    assert!(line.contains("屠夫") && !line.contains("艾兹麦士兵"));
    f.allies.humans = true;
    f.allies.beasts = false;
    assert!(advice::plan(&f, true).contains("前排第3列法里顿屠夫"));
}

#[test]
fn adjacency_and_ranged_reduction_are_not_the_same_as_block() {
    let mut f = Formation::default();
    f.rows[3] = group(Ape, 8);
    f.rows[4] = group(Shaman, 1);
    f.allies.ranged = true;
    f.reserve = Some(Reserve::Gemling);
    let line = advice::plan(&f, true);
    assert!(!line.contains("四臂猿") && !line.contains("萨满"));
    f.allies.block = true;
    assert!(advice::plan(&f, true).contains("四臂猿"));
    f.allies.block = false;
    f.rows[5] = group(Melee, 17);
    assert!(advice::plan(&f, true).contains("萨满"));
    f.rows[5] = None;
    f.rows[2] = group(Shield, 12);
    assert!(advice::plan(&f, false).contains("减免远程"));
}

#[test]
fn expiry_retains_unconfirmed_draft_only_within_same_scene() {
    let mut c = scene(Context::Field);
    let t = Instant::now();
    let draft = c
        .at(
            S,
            Operation::Preview {
                revision: c.revision,
                formation: example(),
            },
            None,
            t,
        )
        .unwrap();
    let old = c.at(S, Operation::Status, None, t + CHECK).unwrap();
    assert!(old.expired && old.formation == draft.formation && !old.advice.contains("射手"));
    assert!(
        c.at(
            S,
            Operation::Confirm {
                revision: old.revision
            },
            None,
            t + CHECK
        )
        .is_err()
    );
    let checked = c
        .at(
            S,
            Operation::Preview {
                revision: old.revision,
                formation: example(),
            },
            None,
            t + CHECK,
        )
        .unwrap();
    let active = c
        .at(
            S,
            Operation::Confirm {
                revision: checked.revision,
            },
            None,
            t + CHECK,
        )
        .unwrap();
    let stale = c.at(S, Operation::Status, None, t + CHECK + FIGHT).unwrap();
    assert!(active.combat && stale.expired && !stale.combat && stale.revision != active.revision);
    c.align(S, 2, (Context::Field, VILLAGE), false, t, None);
    assert_eq!(status(&mut c).formation, Formation::default());
    assert!(
        c.request(
            S,
            Operation::Confirm {
                revision: checked.revision
            },
            None
        )
        .is_err()
    );
}

#[test]
fn profile_and_map_aba_cannot_restore_the_prior_encounter() {
    for (scope, epoch) in [
        ("1:2:8:2", 1),
        ("1:1:8:2", 1),
        ("1:1:7:3", 1),
        ("2:1:7:2", 1),
        (S, 2),
    ] {
        let mut c = scene(Context::Field);
        let stale = c
            .request(
                S,
                Operation::Preview {
                    revision: c.revision,
                    formation: example(),
                },
                None,
            )
            .unwrap();
        c.align(
            scope,
            epoch,
            (Context::Field, VILLAGE),
            false,
            Instant::now(),
            None,
        );
        assert!(
            c.request(
                S,
                Operation::Confirm {
                    revision: stale.revision
                },
                None
            )
            .is_err()
        );
        c.align(S, 1, (Context::Field, VILLAGE), false, Instant::now(), None);
        assert!(
            c.request(
                S,
                Operation::Confirm {
                    revision: stale.revision
                },
                None
            )
            .is_err()
        );
        let latest = status(&mut c);
        assert_eq!(latest.formation, Formation::default());
        assert_ne!(latest.scene, stale.scene);
    }
}

#[test]
fn no_battle_on_other_map_or_town() {
    for context in [Context::Town, Context::Field, Context::Other] {
        let mut c = scene(context);
        c.request(
            S,
            Operation::Select {
                revision: c.revision,
                map: "危机营地".into(),
            },
            None,
        )
        .unwrap();
        c.request(
            S,
            Operation::Preview {
                revision: c.revision,
                formation: example(),
            },
            None,
        )
        .unwrap();
        assert!(
            c.request(
                S,
                Operation::Confirm {
                    revision: c.revision
                },
                None
            )
            .is_err()
        );
    }
}

#[test]
#[ignore = "run in isolation with --ignored --test-threads=1 to own the hidden Win32 class"]
fn tactics_hidden_hud() {
    use crate::{overlay::Mode, pins::Side};
    let temp = std::env::temp_dir().join(format!("campfire-tactics-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    let pins = Pins::start(Mode::Hidden, &temp).unwrap();
    pins.sync(S);
    let mut c = Controller::default();
    let p = Some(&pins);
    c.align(S, 1, (Context::Town, ""), false, Instant::now(), p);
    assert_eq!(pins.tactic_visibility(S), None);
    c.request(
        S,
        Operation::Hints {
            revision: c.revision,
            enabled: true,
        },
        p,
    )
    .unwrap();
    let town = pins.replay_capture(Some("town"));
    assert_eq!(town.len(), 1);
    assert!(town[0].1.contains("Ctrl+Shift+T"));
    c.request(
        S,
        Operation::Hints {
            revision: c.revision,
            enabled: false,
        },
        p,
    )
    .unwrap();
    assert_eq!(pins.tactic_visibility(S), None);
    c.request(
        S,
        Operation::Hints {
            revision: c.revision,
            enabled: true,
        },
        p,
    )
    .unwrap();
    c.align(S, 2, (Context::Field, VILLAGE), false, Instant::now(), p);
    pins.show_text(S, "临时贴条 · 先清侧路", Side::Right)
        .unwrap();
    let prep = pins.replay_capture(Some("preflight"));
    assert_eq!(prep.len(), 2);
    assert!(prep[1].1.contains("核对敌我阵容"));
    c.request(
        S,
        Operation::Preview {
            revision: c.revision,
            formation: example(),
        },
        p,
    )
    .unwrap();
    let armed = pins.replay_capture(Some("armed"));
    assert_eq!(armed.len(), 2);
    assert!(armed[1].1.contains("我已开战"));
    let now = Instant::now();
    assert!(!c.activate(S, p, now));
    assert!(!c.combat && c.armed);
    assert!(c.activate(S, p, now + READ_PROMPT));
    let battle = c.request(S, Operation::Status, p).unwrap();
    assert!(battle.combat);
    let shown = pins.replay_capture(Some("battle"));
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1].1, battle.advice);
    c.request(
        S,
        Operation::Edit {
            revision: battle.revision,
        },
        p,
    )
    .unwrap();
    assert_eq!(pins.replay_frame(false).len(), 1);
    assert!(!c.activate(S, p, Instant::now() + READ_PROMPT));
    c.request(
        S,
        Operation::Hints {
            revision: c.revision,
            enabled: true,
        },
        p,
    )
    .unwrap();
    assert!(!c.armed);
    assert!(
        c.request(
            S,
            Operation::Confirm {
                revision: c.revision
            },
            p
        )
        .is_err()
    );
    c.request(
        S,
        Operation::Preview {
            revision: c.revision,
            formation: example(),
        },
        p,
    )
    .unwrap();
    c.request(
        S,
        Operation::Confirm {
            revision: c.revision,
        },
        p,
    )
    .unwrap();
    pins.tray().hide_all();
    assert!(pins.replay_frame(false).is_empty());
    assert!(c.request(S, Operation::Status, p).unwrap().expired);
    drop(pins);
    std::fs::remove_dir(temp).unwrap();
}

#[test]
fn only_a_single_uninterrupted_matching_town_trip_keeps_the_draft() {
    use crate::engine::Signal;
    fn zone(id: &str, name: &str, safe: bool) -> Signal {
        Signal::Zone {
            id: id.into(),
            name: name.into(),
            safe,
            level: 40,
            at: String::new(),
        }
    }
    for change in [
        "direct",
        "batched",
        "wrong",
        "unknown",
        "boundary",
        "second",
        "time",
        "different_id",
    ] {
        let mut engine = Engine::new(crate::poe2::Poe2);
        engine.source("watching", 1);
        engine.observe(zone("G3_town", "金字塔营地", true), true, 2);
        let mut c = Controller::default();
        c.sync(&engine, 2, true, None);
        assert_eq!(c.context, Context::Town);
        let scope = engine.scene_scope();
        c.request(
            &scope,
            Operation::Select {
                revision: c.revision,
                map: VILLAGE.into(),
            },
            None,
        )
        .unwrap();
        c.request(
            &scope,
            Operation::Preview {
                revision: c.revision,
                formation: example(),
            },
            None,
        )
        .unwrap();
        if change == "time" {
            c.until = Some(Instant::now());
        }
        engine.observe(Signal::Travel, true, 3);
        if change != "batched" {
            c.sync(&engine, 3, true, None);
            assert_eq!(c.context, Context::Loading);
            assert_eq!(c.formation, Formation::default());
        }
        match change {
            "boundary" => {
                engine.observe(Signal::Session, true, 4);
            }
            "unknown" => {
                engine.observe(Signal::Uncertain, true, 4);
            }
            "wrong" => {
                engine.observe(zone("G3_1", "飞沙沼泽", false), true, 4);
            }
            "second" => {
                engine.observe(zone("Conquerors_Picts_Village", VILLAGE, false), true, 4);
            }
            _ => {}
        }
        engine.observe(Signal::Travel, true, 5);
        let id = if change == "different_id" {
            "G3_1"
        } else {
            "Conquerors_Picts_Village2"
        };
        engine.observe(zone(id, VILLAGE, false), true, 6);
        c.sync(&engine, 6, true, None);
        assert_eq!(
            c.formation == example(),
            matches!(change, "direct" | "batched"),
            "{change}"
        );
        assert!(!c.combat);
        assert!(c.transfer.is_none());
    }
}
