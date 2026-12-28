use super::*;

fn in_keth() -> Engine<Poe2> {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G2_4_1", "克斯", 0, true);
    e
}

#[test]
#[cfg(windows)]
fn startup_map_requires_same_bound_profile_and_never_replays_a_visit() {
    let mut e = game();
    e.source("watching", 0);
    let rev = e.journal.revision();
    e.update(BindProfile(format!("{rev}:模拟一号")), 0);
    e.observe(Signal::Session, true, 1);
    e.journal.login(
        crate::journal::Resume {
            pid: 17,
            login: [0; 32],
            guard: [0; 32],
            offset: 500,
            profile: None,
        },
        true,
        false,
        HashSet::new(),
        None,
    );
    let at = "2026/12/28 20:05:06";
    e.recover_field(17, "G4_8b".into(), "阿拉斯塔".into(), 52, at.into());
    assert_eq!(e.checklist_summary(2), ("identity", 0, 0));
    assert!(e.checklist(2).is_none());
    let rev = e.journal.revision();
    let s = e.update(BindProfile(format!("{rev}:模拟一号")), 1);
    assert!(s.sensing.historical && s.sensing.restored);
    assert_eq!(s.sensing.area_at, at);
    assert_eq!(s.sensing.events, 0);
    assert!(s.campaign.visited.is_empty());
    assert!(alerts(&s).is_empty());
    let map = e.checklist(1000).unwrap();
    assert_eq!(map.client, Some(17));
    assert_eq!(map.rows.len(), 1);
    let token = map.rows[0].token.clone();
    assert!(e.checklist_click(token.clone(), 1001));
    assert_eq!(e.checklist_summary(1002).0, "undo");
    e.update(Profile("2".into()), 2);
    assert!(!e.checklist_click(token, 2001));
    assert!(e.checklist(2001).is_none());
    assert!(e.journal.snapshot(2002).marks.is_empty());
}

#[test]
#[cfg(windows)]
fn workbench_distinguishes_town_from_history_and_counts_only_live_pending_rows() {
    let mut e = game();
    e.source("paused", 0);
    assert_eq!(e.checklist_summary(0), ("paused", 0, 0));
    e.source("watching", 0);
    visit(&mut e, "G2_4_1", "克斯", 0, false);
    assert_eq!(e.checklist_summary(0), ("waiting", 0, 0));
    e.observe(Signal::Travel, true, 1000);
    assert_eq!(e.checklist_summary(1000), ("loading", 0, 0));
    visit(&mut e, "G1_town", "克里费尔营地", 2, true);
    assert_eq!(e.update(State, 70).location, "unknown");
    assert_eq!(e.checklist_summary(70000), ("town", 0, 0));
    visit(&mut e, "G2_4_1", "克斯", 71, true);
    assert_eq!(e.checklist_summary(71000), ("ready", 2, 1));
    let view = e.checklist(71000).unwrap();
    assert!(e.checklist_click(view.rows[0].token.clone(), 71001));
    assert_eq!(e.checklist_summary(71002), ("ready", 1, 1));
    assert!(e.checklist_click(view.rows[1].token.clone(), 71003));
    assert_eq!(e.checklist_summary(71004), ("undo", 0, 1));
    assert_eq!(e.checklist_summary(76003), ("filtered", 0, 1));
    e.update(Mark("keth-amulet:skipped".into()), 76);
    assert_eq!(e.checklist_summary(76004), ("empty", 0, 0));
    e.update(Profile("2".into()), 77);
    assert_eq!(e.checklist_summary(77000), ("waiting", 0, 0));
    e.update(Town, 78);
    assert_eq!(e.checklist_summary(78000), ("waiting", 0, 0));
}

#[test]
fn only_known_live_maps_with_structured_targets_have_rows() {
    let mut e = game();
    e.source("watching", 0);
    let atlas = Journal::new(Poe2.atlas());
    for (i, a) in atlas.atlas.maps.iter().enumerate() {
        let at = i as u64 * 1000;
        for id in &a.ids {
            visit(&mut e, id, &a.name, i as u64, true);
            for flags in 0..8 {
                e.journal.configure_checklist(OverlayPriorities {
                    recommended: flags & 1 != 0,
                    optional: flags & 2 != 0,
                    exploration: flags & 4 != 0,
                });
                let expected: Vec<_> = a
                    .rewards
                    .iter()
                    .filter(|r| r.overlay_ids.as_ref().is_none_or(|ids| ids.contains(id)))
                    .filter(|r| match r.priority {
                        Priority::Permanent => true,
                        Priority::Recommended => flags & 1 != 0,
                        Priority::Optional => flags & 2 != 0,
                        Priority::Exploration => flags & 4 != 0,
                    })
                    .collect();
                let view = e.checklist(at);
                if expected.is_empty() {
                    assert_eq!(view, None);
                    continue;
                }
                let view = view.unwrap();
                assert_eq!(view.area, a.name);
                assert_eq!(view.profile, 1);
                assert_eq!(view.rows.len(), expected.len());
                for (row, reward) in view.rows.iter().zip(expected) {
                    assert_eq!(row.priority, reward.priority);
                    assert!(row.label.starts_with(&reward.check));
                    assert!(
                        !row.done && row.label.chars().count() <= 14,
                        "{name} / {label}",
                        name = a.name,
                        label = row.label
                    );
                }
            }
        }
    }
    for (id, name, live) in [
        ("G1_2", "克斯", true),
        ("G2_4_1", "猎场", true),
        ("G2_4_1", "克斯", false),
    ] {
        visit(&mut e, id, name, 60, live);
        assert!(e.checklist(60000).is_none());
    }
}

#[test]
#[cfg(windows)]
fn field_confirmation_keeps_eligible_rows_but_replaces_every_old_handle() {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G2_2", "叛徒小径", 1, true);
    let old = e.checklist(1000).unwrap().rows[0].token.clone();
    for step in [2, 5] {
        let revision = e.journal.revision();
        e.update(BindProfile(format!("{revision}:虚构一号")), step);
        assert_eq!(e.checklist_summary(step * 1000), ("ready", 2, 0));
        assert!(!e.checklist_click(old.clone(), step * 1000 + 1));
        if step == 2 {
            e.update(AutoSwitch(false), 3);
            visit(&mut e, "G2_2", "叛徒小径", 4, true);
        }
    }
    let active = e.checklist(6000).unwrap().rows[0].token.clone();
    e.update(Profile("2".into()), 7);
    let revision = e.journal.revision();
    e.update(BindProfile(format!("{revision}:虚构二号")), 8);
    assert!(!e.checklist_click(active, 8001));
    assert_eq!(e.checklist_summary(8002), ("waiting", 0, 0));
    assert!(e.journal.snapshot(8003).marks.is_empty());
}

#[test]
#[cfg(windows)]
fn confirmation_never_revives_history_manual_or_disconnected_visits() {
    for scenario in [
        "history",
        "manual",
        "loading",
        "disconnect",
        "session",
        "logout",
        "town",
    ] {
        let mut e = game();
        e.source("watching", 0);
        visit(&mut e, "G2_2", "叛徒小径", 1, scenario != "history");
        match scenario {
            "manual" => {
                e.update(Explore, 2);
            }
            "loading" => {
                e.observe(Signal::Travel, true, 2000);
            }
            "disconnect" => {
                e.source("missing", 2000);
            }
            "session" => {
                e.observe(Signal::Session, true, 2000);
            }
            "logout" => {
                e.update(Reset, 2);
            }
            "town" => visit(&mut e, "G2_town", "阿杜拉的商队", 2, true),
            _ => {}
        }
        let revision = e.journal.revision();
        e.update(BindProfile(format!("{revision}:虚构一号")), 3);
        assert!(e.checklist(3000).is_none(), "{scenario}");
        assert_eq!(e.checklist_summary(3000), ("waiting", 0, 0), "{scenario}");
    }
}

#[test]
#[cfg(windows)]
fn halani_has_instance_specific_rows_and_separate_hidden_reasons() {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G2_3", "哈拉尼之门", 1, true);
    let old = e.checklist(1000).unwrap().rows[0].token.clone();
    assert_eq!(e.checklist_summary(1000), ("ready", 1, 0));
    for (t, id) in [(2, "G2_3a"), (3, "G2_3s")] {
        visit(&mut e, id, "哈拉尼之门", t, true);
        assert_eq!(e.checklist_summary(t * 1000), ("restricted", 0, 0));
        assert!(!e.checklist_click(old.clone(), t * 1000 + 1));
    }
    let revision = e.journal.revision();
    e.update(BindProfile(format!("{revision}:虚构一号")), 4);
    assert_eq!(e.checklist_summary(4000), ("restricted", 0, 0));
    visit(&mut e, "G2_2", "哈拉尼之门", 5, true);
    assert_eq!(e.checklist_summary(5000), ("unrecognized", 0, 0));
    visit(&mut e, "G1_10", "盘根幽穴", 6, true);
    assert_eq!(e.checklist_summary(6000), ("unlisted", 0, 0));
    assert_eq!(e.field_notice(6000, || true), Some("本图暂无单列待办"));
    visit(&mut e, "G2_3", "哈拉尼之门", 7, true);
    e.journal.configure_checklist(OverlayPriorities {
        recommended: false,
        ..Default::default()
    });
    assert_eq!(e.checklist_summary(7000), ("filtered", 0, 1));
    e.journal.configure_checklist(OverlayPriorities::default());
    assert!(!e.checklist_click(old, 7001));
    let row = &e.checklist(7002).unwrap().rows[0];
    assert!(row.label.contains("扎卡"));
    assert!(e.checklist_click(row.token.clone(), 7003));
    assert_eq!(e.journal.status("halani-zarka"), "done");
    assert_eq!(e.checklist_summary(12003), ("empty", 0, 0));
    visit(&mut e, "G2_town", "阿杜拉的商队", 13, true);
    assert_eq!(e.checklist_summary(13000), ("town", 0, 0));
    assert!(alerts(&e.update(State, 21)).is_empty());
}

#[test]
#[cfg(windows)]
fn quiet_visit_is_short_speaks_once_and_has_neither_tasks_nor_marks() {
    let mut e = game();
    e.source("watching", 0);
    e.update(Voice(true), 0);
    visit(&mut e, "G2_12", "无畏战车", 1, true);
    assert_eq!(e.checklist_summary(1000), ("quiet", 0, 0));
    assert!(e.checklist(1000).is_none());
    let line = e.field_notice(1000, || true).unwrap();
    assert!(line.contains("暂无特别"));
    assert_eq!(e.speech.take().as_deref(), Some(line));
    assert_eq!(e.field_notice(4999, || true), Some(line));
    assert!(e.speech.is_none());
    assert!(e.field_notice(5000, || true).is_none());
    visit(&mut e, "G2_12", "无畏战车", 60, true);
    assert!(e.field_notice(60_000, || true).is_none());
    e.update(Voice(false), 60);
    visit(&mut e, "G2_12", "无畏战车", 61, true);
    assert_eq!(e.field_notice(61_000, || true), Some(line));
    assert!(e.speech.is_none());
    assert!(e.field_notice(61_100, || false).is_none());
    assert!(e.field_notice(61_200, || true).is_none());
    let s = e.update(State, 62);
    assert!(s.campaign.marks.is_empty() && s.campaign.next.is_empty() && alerts(&s).is_empty());
}

#[test]
#[cfg(windows)]
fn never_reinterpret_an_empty_or_stale_checklist_as_a_quiet_visit() {
    for (id, name, live) in [
        ("G2_12", "无畏战车", false),
        ("G2_12", "克斯", true),
        ("UNKNOWN", "无畏战车", true),
        ("G2_town", "阿杜拉的商队", true),
        ("G2_3a", "哈拉尼之门", true),
        ("G2_3", "哈拉尼之门", true),
        ("G2_4_1", "克斯", true),
    ] {
        let mut e = game();
        e.source("watching", 0);
        e.update(Mark("queen:done".into()), 0);
        e.journal.configure_checklist(OverlayPriorities {
            recommended: false,
            ..Default::default()
        });
        visit(&mut e, "G2_12", "无畏战车", 1, true);
        visit(&mut e, id, name, 2, live);
        assert!(e.checklist(2000).is_none());
        assert!(e.field_notice(2000, || true).is_none(), "{id}");
    }
    for action in [
        Quiet,
        Mute,
        Loading,
        Explore,
        Town,
        Reset,
        Profile("2".into()),
    ] {
        let mut e = game();
        e.source("watching", 0);
        visit(&mut e, "G2_12", "无畏战车", 1, true);
        e.update(action, 2);
        assert!(e.field_notice(2000, || true).is_none());
    }
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G2_12", "无畏战车", 1, true);
    assert!(e.field_notice(1000, || false).is_none());
    assert!(e.field_notice(1100, || true).is_none());
    visit(&mut e, "G2_12", "无畏战车", 2, true);
    e.observe(Signal::Travel, true, 2100);
    assert!(e.field_notice(2100, || true).is_none());
    visit(&mut e, "G2_12", "无畏战车", 3, true);
    e.source("paused", 3100);
    assert!(e.field_notice(3100, || true).is_none());
    e.source("watching", 4000);
    let revision = e.journal.revision();
    e.update(BindProfile(format!("{revision}:虚构一号")), 4);
    e.observe(Signal::Session, true, 5000);
    visit(&mut e, "G2_12", "无畏战车", 6, true);
    assert!(e.journal.locked());
    let revision = e.journal.revision();
    e.update(BindProfile(format!("{revision}:虚构一号")), 7);
    assert!(e.field_notice(7000, || true).is_none());
}

#[test]
fn independent_rows_undo_in_place_and_expire_exactly_at_five_seconds() {
    let mut e = in_keth();
    let initial = e.checklist(1).unwrap();
    assert_eq!(initial.rows[0].label, "使用女王的专精之书");
    assert_eq!(initial.rows[1].label, "拾取卡芭菈部族遗物");
    let queen = initial.rows[0].token.clone();
    let relic = initial.rows[1].token.clone();
    assert!(e.checklist_click(queen.clone(), 100));
    assert!(!e.checklist_click(queen, 101));
    let view = e.checklist(102).unwrap();
    assert!(view.rows[0].done && !view.rows[1].done);
    assert_eq!(view.rows[1].token, relic);
    let undo = view.rows[0].token.clone();
    assert!(e.checklist_click(relic, 200));
    assert!(e.checklist_click(undo.clone(), 5099));
    assert!(!e.checklist_click(undo, 5099));
    let s = e.update_ms(State, 5100);
    assert_eq!(s.campaign.marks.len(), 1);
    assert_eq!(s.campaign.marks["kabala"], "done");
    assert_eq!(s.campaign.next, "queen");
    let view = e.checklist(5199).unwrap();
    assert!(!view.rows[0].done && view.rows[1].done);
    assert!(!e.checklist_click(view.rows[1].token.clone(), 5200));
    assert!(e.checklist_click(view.rows[0].token.clone(), 5201));
    assert!(e.checklist(10201).is_none());
    visit(&mut e, "G2_town", "阿杜拉的商队", 11, true);
    assert!(alerts(&e.update(State, 19)).is_empty());
}

#[test]
fn stale_clicks_and_undos_cannot_change_other_visits_or_profiles() {
    let mut e = in_keth();
    let first = e.checklist(0).unwrap().rows[0].token.clone();
    visit(&mut e, "G2_4_1", "克斯", 1, true);
    assert!(!e.checklist_click(first, 1000));
    let edited = e.checklist(1000).unwrap().rows[0].token.clone();
    e.update_ms(Mark("queen:skipped".into()), 1010);
    assert_eq!(e.checklist(1010).unwrap().rows.len(), 1);
    e.update_ms(Mark("queen:unsure".into()), 1011);
    assert!(!e.checklist_click(edited, 1012));
    let fresh = e.checklist(1013).unwrap().rows[0].token.clone();
    assert!(e.checklist_click(fresh, 1014));
    let undo = e.checklist(1015).unwrap().rows[0].token.clone();
    e.update_ms(Mark("queen:done".into()), 1016);
    assert!(!e.checklist_click(undo, 1017));
    let mut prior = e.checklist(1018).unwrap().rows[0].token.clone();
    for (i, action) in [Profile("2".into()), Reset, Town, Explore, Loading, Death]
        .into_iter()
        .enumerate()
    {
        let t = 2 + i as u64;
        e.update(action, t);
        assert!(e.checklist(t * 1000).is_none());
        assert!(!e.checklist_click(prior.clone(), t * 1000));
        visit(&mut e, "G2_4_1", "克斯", t, true);
        assert!(!e.checklist_click(prior, t * 1000));
        let new = e.checklist(t * 1000).unwrap();
        assert_eq!(new.profile, 2);
        assert_eq!(new.rows.len(), 2);
        prior = new.rows[0].token.clone();
    }
    let s = e.update(Profile("1".into()), 9);
    assert_eq!(s.campaign.marks["queen"], "done");
    assert!(!s.campaign.marks.contains_key("kabala"));
}

#[test]
fn undo_restores_original_manual_deadline_without_disturbing_coaching() {
    let mut e = in_keth();
    e.update(AutoCheck(false), 0);
    e.update(Mark("queen:pending".into()), 1);
    e.update(Clue("kabala".into()), 2);
    let (_tx, rx) = std::sync::mpsc::channel();
    e.pending = Some(rx);
    e.speech = Some("现有播报".into());
    let mark = e.checklist(3000).unwrap().rows[0].token.clone();
    assert!(e.checklist_click(mark, 3000));
    assert_eq!(e.journal.candidate(3001), None);
    let undo = e.checklist(3001).unwrap().rows[0].token.clone();
    assert!(e.checklist_click(undo, 7000));
    assert_eq!(e.journal.candidate(600999), Some("queen"));
    assert_eq!(e.journal.candidate(601000), None);
    assert_eq!(e.journal.focus, "kabala");
    assert_eq!(e.speech.as_deref(), Some("现有播报"));
    assert!(e.pending.is_some());
    assert_eq!(e.update_ms(State, 7001).campaign.marks["queen"], "pending");
}

#[test]
fn linked_relic_counts_are_manual_and_never_auto_complete_the_altar() {
    let mut e = in_keth();
    let token = e.checklist(0).unwrap().rows[1].token.clone();
    assert!(e.checklist_click(token, 1));
    visit(&mut e, "G2_6", "巨人之谷", 1, true);
    assert_eq!(
        e.checklist(1000).unwrap().rows[0].label,
        "远古誓言·遗物已勾 1/2"
    );
    e.update(Mark("sun:done".into()), 2);
    let row = &e.checklist(2000).unwrap().rows[0];
    assert!(row.label.ends_with("2/2"));
    assert!(!row.done);
    assert!(!e.update(State, 3).campaign.marks.contains_key("vows"));
}

#[test]
fn persistence_is_shared_and_a_bad_save_is_never_overwritten() {
    let dir = profile_dir();
    let path = dir.join("poe2-progress-v3.json");
    let mut e = game();
    e.journal.attach_profiles(&dir);
    e.source("watching", 0);
    visit(&mut e, "G2_4_1", "克斯", 0, true);
    let token = e.checklist(0).unwrap().rows[0].token.clone();
    assert!(e.checklist_click(token, 1));
    let mut reopened = game();
    reopened.journal.attach_profiles(&dir);
    reopened.source("watching", 0);
    visit(&mut reopened, "G2_4_1", "克斯", 0, true);
    let view = reopened.checklist(0).unwrap();
    assert!(!view.save_error);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.rows[0].label, "拾取卡芭菈部族遗物");
    fs::write(&path, "invalid").unwrap();
    let mut damaged = game();
    damaged.journal.attach_profiles(&dir);
    damaged.source("watching", 0);
    visit(&mut damaged, "G2_4_1", "克斯", 0, true);
    let token = damaged.checklist(0).unwrap().rows[0].token.clone();
    assert!(damaged.checklist_click(token, 1));
    let view = damaged.checklist(2).unwrap();
    assert!(view.save_error && view.rows[0].done);
    assert_eq!(fs::read_to_string(&path).unwrap(), "invalid");
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn hunting_gems_have_independent_check_and_undo_and_never_prompt_on_return() {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G1_11", "猎场", 0, true);
    let rows = e.checklist(0).unwrap().rows;
    assert_eq!(rows.len(), 3);
    assert!(rows[0].label.contains("巨鸦"));
    assert!(rows[1].label.contains("驱灵祭坛") && rows[1].label.contains("4级"));
    assert!(rows[2].label.contains("树精法阵") && rows[2].label.contains("1级"));
    assert!(e.checklist_click(rows[2].token.clone(), 100));
    assert_eq!(e.journal.status("hunting-dryad"), "done");
    assert_eq!(e.journal.status("hunting-ritual"), "unsure");
    assert_eq!(e.journal.candidate(101), Some("crow"));
    let undo = e.checklist(101).unwrap().rows[2].token.clone();
    assert!(e.checklist_click(rows[1].token.clone(), 200));
    assert!(e.checklist_click(rows[0].token.clone(), 300));
    assert!(e.checklist_click(undo, 5099));
    assert_eq!(e.journal.status("hunting-dryad"), "unsure");
    assert_eq!(e.journal.status("hunting-ritual"), "done");
    assert_eq!(e.journal.candidate(5100), None);
    assert_eq!(e.checklist(5300).unwrap().rows.len(), 1);
    visit(&mut e, "G1_town", "克里费尔营地", 6, true);
    assert!(alerts(&e.update(State, 16)).is_empty());
}

#[test]
#[cfg(windows)]
fn filters_rotate_old_tokens_hide_only_pending_and_do_not_change_marks() {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G1_11", "猎场", 0, true);
    let rows = e.checklist(0).unwrap().rows;
    assert!(e.checklist_click(rows[1].token.clone(), 100));
    let undo = e.checklist(101).unwrap().rows[1].token.clone();
    e.journal.configure_checklist(OverlayPriorities {
        recommended: false,
        ..Default::default()
    });
    assert_eq!(e.checklist_summary(102), ("ready", 1, 1));
    assert!(!e.checklist_click(undo, 103));
    assert!(!e.checklist_click(rows[0].token.clone(), 104));
    assert!(!e.checklist_click(rows[2].token.clone(), 105));
    e.update_ms(Mark("crow:done".into()), 106);
    assert_eq!(e.checklist_summary(107), ("filtered", 0, 1));
    assert!(e.checklist(107).is_none());
    e.journal.configure_checklist(OverlayPriorities::default());
    assert_eq!(e.checklist_summary(108), ("ready", 1, 0));
    assert!(!e.checklist_click(rows[2].token.clone(), 109));
    assert_eq!(e.journal.status("hunting-ritual"), "done");
    assert_eq!(e.journal.status("hunting-dryad"), "unsure");
    assert!(e.checklist(110).unwrap().rows[0].label.contains("树精法阵"));
}
