use super::*;

fn in_keth() -> Engine<Poe2> {
    let mut e = game();
    e.source("watching", 0);
    visit(&mut e, "G2_4_1", "克斯", 0, true);
    e
}

#[test]
#[cfg(windows)]
fn workbench_distinguishes_town_from_history_and_counts_only_live_pending_rows() {
    let mut e = game();
    e.source("paused", 0);
    assert_eq!(e.checklist_summary(0), ("paused", 0));
    e.source("watching", 0);
    visit(&mut e, "G2_4_1", "克斯", 0, false);
    assert_eq!(e.checklist_summary(0), ("waiting", 0));
    e.observe(Signal::Travel, true, 1000);
    assert_eq!(e.checklist_summary(1000), ("loading", 0));
    visit(&mut e, "G1_town", "克里费尔营地", 2, true);
    assert_eq!(e.update(State, 70).location, "unknown");
    assert_eq!(e.checklist_summary(70000), ("town", 0));
    visit(&mut e, "G2_4_1", "克斯", 71, true);
    assert_eq!(e.checklist_summary(71000), ("ready", 2));
    let view = e.checklist(71000).unwrap();
    assert!(e.checklist_click(view.rows[0].token.clone(), 71001));
    assert_eq!(e.checklist_summary(71002), ("ready", 1));
    assert!(e.checklist_click(view.rows[1].token.clone(), 71003));
    assert_eq!(e.checklist_summary(71004), ("undo", 0));
    assert_eq!(e.checklist_summary(76003), ("empty", 0));
    e.update(Profile("2".into()), 77);
    assert_eq!(e.checklist_summary(77000), ("waiting", 0));
    e.update(Town, 78);
    assert_eq!(e.checklist_summary(78000), ("waiting", 0));
}

#[test]
fn only_known_live_maps_with_structured_targets_have_rows() {
    let mut e = game();
    e.source("watching", 0);
    let mut maps = 0;
    let atlas = Journal::new(Poe2.atlas());
    for (i, a) in atlas.atlas.maps.iter().enumerate() {
        visit(&mut e, &a.ids[0], &a.name, i as u64, true);
        let view = e.checklist(i as u64 * 1000);
        if a.rewards.is_empty() {
            assert_eq!(view, None);
        } else {
            maps += 1;
            let view = view.unwrap();
            assert_eq!(view.area, a.name);
            assert_eq!(view.profile, 1);
            assert_eq!(view.rows.len(), a.rewards.len());
            assert!(
                view.rows
                    .iter()
                    .all(|r| !r.done && r.label.chars().count() <= 14)
            );
        }
    }
    assert_eq!(maps, 16);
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
    let path = std::env::temp_dir().join(format!("cf-live-{}.json", getrandom::u64().unwrap()));
    let mut e = game();
    e.journal.attach(path.clone());
    e.source("watching", 0);
    visit(&mut e, "G2_4_1", "克斯", 0, true);
    let token = e.checklist(0).unwrap().rows[0].token.clone();
    assert!(e.checklist_click(token, 1));
    let mut reopened = game();
    reopened.journal.attach(path.clone());
    reopened.source("watching", 0);
    visit(&mut reopened, "G2_4_1", "克斯", 0, true);
    let view = reopened.checklist(0).unwrap();
    assert!(!view.save_error);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.rows[0].label, "拾取卡芭菈部族遗物");
    fs::write(&path, "invalid").unwrap();
    let mut damaged = game();
    damaged.journal.attach(path.clone());
    damaged.source("watching", 0);
    visit(&mut damaged, "G2_4_1", "克斯", 0, true);
    let token = damaged.checklist(0).unwrap().rows[0].token.clone();
    assert!(damaged.checklist_click(token, 1));
    let view = damaged.checklist(2).unwrap();
    assert!(view.save_error && view.rows[0].done);
    assert_eq!(fs::read_to_string(&path).unwrap(), "invalid");
    fs::remove_file(path).unwrap();
}
