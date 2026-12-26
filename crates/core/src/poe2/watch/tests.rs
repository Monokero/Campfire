use super::*;
use campfire_protocol::{Action::*, Snapshot};
use std::{fs, io::Write};

const TOWN: &str = "克里费尔营地";
const FIELD: &str = "猎场";
fn line(tick: u64, text: &str) -> String {
    let kind = if text.starts_with("Generating level") {
        "DEBUG"
    } else {
        "INFO"
    };
    format!("2026/12/19 09:10:11 {tick} c000beef [{kind} Client 123] {text}\r\n")
}
fn entered(tick: u64, id: &str, name: &str) -> String {
    line(
        tick,
        &format!("Generating level 10 area \"{id}\" with seed 42"),
    ) + &line(
        tick,
        &format!("[LOADING SCREEN] ({name}) Duration = 1.45 seconds"),
    )
}
fn fresh() -> (Engine<Poe2>, Cursor) {
    let mut e = Engine::new(Poe2);
    e.source("watching", 0);
    (e, Cursor::default())
}

#[test]
fn login_requires_fresh_proof_and_rebuilds_only_new_field_rows() {
    let (mut e, mut c) = fresh();
    let role = "虚拟旅人";
    let r = e.update_ms(State, 0).campaign.revision;
    e.update_ms(BindProfile(format!("{r}:{role}")), 0);
    c.feed(entered(1, "G1_11", FIELD).as_bytes(), true, 1, &mut e, 1);
    let token = e.checklist(1).unwrap().rows[0].token.clone();
    let old = e.update_ms(Note("上局的约定".into()), 2);
    let (tx, rx) = std::sync::mpsc::channel();
    e.pending = Some(rx);
    let rows = line(3, "Connected to example.invalid")
        + &line(4, "Generating level 12 area \"G1_11\" with seed 42")
        + &line(5, ": 当前聊天频道：1")
        + &line(6, ": 当前交易频道：2")
        + &line(7, "[LOADING SCREEN] (猎场) Duration = 1 seconds");
    assert!(c.feed(rows.as_bytes(), true, 7, &mut e, 7));
    assert!(tx.send("丢弃".into()).is_err());
    let s = e.update_ms(State, 8);
    assert!(s.campaign.locked && s.note.is_empty() && !s.thinking);
    assert_eq!(s.sensing.area, FIELD);
    assert_eq!(s.campaign.revision, old.campaign.revision + 1);
    assert!(e.checklist(8).is_none());
    let levels = line(9, ": 虚拟队友 进入了此区域。")
        + &line(10, ": 虚拟队友（战士）目前等级： 14")
        + &line(11, ": 虚拟旅人（游侠）目前等级： 13");
    c.feed(levels.as_bytes(), true, 11, &mut e, 11);
    let s = e.update_ms(State, 11);
    assert_eq!(s.campaign.identity, "matched");
    assert_eq!(s.campaign.candidates.len(), 1);
    assert_eq!(s.campaign.profiles[0].character.level, 13);
    assert_eq!(e.checklist(12).unwrap().area, FIELD);
    assert!(!e.checklist_click(token, 12));
    let old_click = format!("{}:crow:done", old.campaign.revision);
    assert!(e.update_ms(Mark(old_click), 13).campaign.marks.is_empty());
}

#[test]
fn channel_login_without_connection_and_explicit_confirmation() {
    let (mut e, mut c) = fresh();
    let r = e.update_ms(State, 0).campaign.revision;
    e.update_ms(BindProfile(format!("{r}:示例角色")), 0);
    let rows = line(1, "Generating level 12 area \"G1_11\" with seed 42")
        + &line(2, ": 当前交易频道：2")
        + &line(3, ": 当前聊天频道：1")
        + &line(4, "[LOADING SCREEN] (猎场) Duration = 1 seconds");
    c.feed(rows.as_bytes(), true, 4, &mut e, 4);
    let s = e.update_ms(State, 5);
    assert!(s.campaign.locked);
    assert_eq!(s.campaign.revision, r + 2);
    assert!(e.checklist(5).is_none());
    let confirm = format!("{}:示例角色", s.campaign.revision);
    let s = e.update_ms(BindProfile(confirm), 6);
    assert!(!s.campaign.locked);
    assert_eq!(e.checklist(6).unwrap().area, FIELD);
    let peer = line(7, ": 示例角色 离开了此区域。");
    c.feed(peer.as_bytes(), true, 7, &mut e, 7);
    assert!(e.update_ms(State, 8).campaign.locked);
    assert!(e.checklist(8).is_none());
}
fn alerts(s: &Snapshot) -> usize {
    s.history.iter().filter(|x| x.kind == "alert").count()
}

#[test]
fn live_checklist_follows_confirmed_pairs_and_invalidates_late_clicks() {
    let (mut e, mut c) = fresh();
    let zone = entered(100, "G1_11", FIELD);
    c.feed(zone.as_bytes(), false, 100, &mut e, 1);
    assert!(e.checklist(1).is_none());
    c.feed(zone.as_bytes(), true, 13_000, &mut e, 2);
    assert!(e.checklist(2).is_none());
    c.feed(zone.as_bytes(), true, 110, &mut e, 3);
    let first = e.checklist(3).unwrap().rows[0].token.clone();
    c.feed(
        line(111, ": 你得到了 2 点武器组天赋点。").as_bytes(),
        true,
        111,
        &mut e,
        4,
    );
    assert_eq!(e.checklist(4).unwrap().rows[0].token, first);
    for (i, event) in [
        "Connecting to instance server at test",
        "Abnormal disconnect: test",
        "[STREAMLINE] Shutdown",
    ]
    .into_iter()
    .enumerate()
    {
        let t = 5 + i as u64;
        let token = e.checklist(t).unwrap().rows[0].token.clone();
        c.feed(line(120, event).as_bytes(), true, 120, &mut e, t);
        assert!(e.checklist(t).is_none());
        c.feed(
            entered(121, "G1_11", FIELD).as_bytes(),
            true,
            121,
            &mut e,
            t,
        );
        assert!(!e.checklist_click(token, t));
    }
    for (i, status) in ["paused", "missing", "reopening", "unavailable"]
        .into_iter()
        .enumerate()
    {
        let t = 10 + i as u64;
        let token = e.checklist(t).unwrap().rows[0].token.clone();
        e.source(status, t);
        assert!(e.checklist(t).is_none());
        e.source("watching", t);
        assert!(e.checklist(t).is_none());
        c.feed(
            entered(131, "G1_11", FIELD).as_bytes(),
            true,
            131,
            &mut e,
            t,
        );
        assert!(!e.checklist_click(token, t));
    }
    c.feed(
        entered(150, "G1_town", TOWN).as_bytes(),
        true,
        150,
        &mut e,
        20,
    );
    assert!(e.checklist(20).is_none());
    assert!(e.update_ms(State, 21).campaign.marks.is_empty());
}

#[test]
fn no_retroactive_decisions_or_chat_leakage() {
    let (mut e, mut c) = fresh();
    e.update(Pending, 0);
    let prior = entered(100, "G1_town", TOWN)
        + &line(101, ": 测试号（决斗者）目前等级： 13")
        + &line(103, ": 测试号 被击败了。");
    c.feed(prior.as_bytes(), false, 103, &mut e, 50);
    for fake in [
        "#某人: : 测试号 被击败了。",
        "@私聊: 回城提醒我卖装备",
        "[SCENE] Set Source [克里费尔营地]",
        ": [INFO Client 999] : 测试号 被击败了。",
        ": 测试号: 鉴定了 3 件物品",
        "<G> : 完成交易。",
    ] {
        c.feed(line(500, fake).as_bytes(), true, 500, &mut e, 500);
    }
    let s = e.update(State, 12);
    assert_eq!((s.deaths, s.sensing.events, alerts(&s)), (0, 0, 0));
    assert!(s.sensing.historical && s.sensing.last_level.is_empty());
    assert_eq!(s.campaign.candidates[0].level, 13);
    assert!(s.campaign.profiles[0].character.name.is_empty());
    assert_eq!(s.sensing.area_level, 10);
    let json = serde_json::to_string(&(&s.sensing, &s.history, &s.trace)).unwrap();
    assert!(!json.contains("测试号") && !json.contains("私聊"));
    assert!(
        e.update(Say("我现在在哪？".into()), 14)
            .history
            .last()
            .unwrap()
            .text
            .contains("监听前")
    );
    assert!(
        e.update(Say("我几级了".into()), 15)
            .history
            .last()
            .unwrap()
            .text
            .contains("还没看到")
    );
}

#[test]
fn only_confirmed_town_can_fire_and_departure_cancels() {
    let (mut e, mut c) = fresh();
    e.update(Note("仓库".into()), 0);
    e.update(Voice(true), 0);
    for (i, (code, area)) in [
        ("G1_11", TOWN),
        ("G1_town", FIELD),
        ("FakeTown", "未知营地"),
    ]
    .iter()
    .enumerate()
    {
        let t = i as u64 * 10000;
        c.feed(entered(t, code, area).as_bytes(), true, t, &mut e, t);
        assert_eq!(alerts(&e.update_ms(State, t + 9000)), 0);
    }
    c.feed(
        entered(30000, "G1_town", TOWN).as_bytes(),
        true,
        30000,
        &mut e,
        30000,
    );
    assert_eq!(e.update_ms(State, 37999).waiting, Some(1));
    assert!(c.feed(
        line(37999, "Connecting to instance server at dummy").as_bytes(),
        true,
        37999,
        &mut e,
        37999
    ));
    assert_eq!(alerts(&e.update(State, 42)), 0);
    c.feed(
        entered(43000, "HideoutSummit", "藏身处：众神高原").as_bytes(),
        true,
        43000,
        &mut e,
        43000,
    );
    assert!(e.alert_due(51000));
    assert_eq!(alerts(&e.update(State, 51)), 1);
    assert!(e.speech.as_ref().unwrap().contains("仓库"));
    assert_eq!(alerts(&e.update(State, 59)), 1);
}

#[test]
fn load_pair_belongs_to_one_client_and_allows_slow_disks() {
    let (mut e, mut c) = fresh();
    let start = line(15000, "Generating level 10 area \"G1_town\" with seed 45");
    let finish = line(
        91000,
        "[LOADING SCREEN] (克里费尔营地) Duration = 76.1 seconds",
    );
    for bad in [
        finish.replace("Client 123", "Client 124"),
        finish.replace("91000", "310000"),
        finish.replace("91000", "10000"),
    ] {
        c.feed(start.as_bytes(), true, 15000, &mut e, 100);
        c.feed(bad.as_bytes(), true, 91000, &mut e, 101);
        assert_ne!(e.update_ms(State, 102).location, "town");
    }
    c.feed(start.as_bytes(), true, 15000, &mut e, 105);
    c.feed(finish.as_bytes(), true, 91000, &mut e, 106);
    assert_eq!(e.update_ms(State, 106).location, "town");
    c.feed(finish.as_bytes(), true, 91000, &mut e, 107);
    assert_eq!(e.update_ms(State, 108).location, "unknown");
}

#[test]
fn actor_filter_dedup_and_new_field() {
    let (mut e, mut c) = fresh();
    let rows = entered(100, "G1_11", FIELD)
        + &line(110, ": 示例 被击败了。")
        + &line(120, ": 示例（决斗者）目前等级： 13")
        + &line(125, ": 其他人 被击败了。");
    c.feed(rows.as_bytes(), true, 130, &mut e, 130);
    assert_eq!(e.update_ms(State, 130).deaths, 0);
    for t in [3000, 6000, 9000] {
        let rows = line(t, ": 示例 被击败了。")
            + &line(t + 15, ": 示例 被 虚构怪物 击败了。")
            + &line(t + 90, ": 示例 被击败了。");
        c.feed(rows.as_bytes(), true, t + 100, &mut e, t);
    }
    let s = e.update(State, 10);
    assert_eq!(s.deaths, 3);
    assert_eq!(s.campaign.profiles[0].character.name, "示例");
    assert!(
        !serde_json::to_string(&(&s.sensing, &s.history, &s.trace))
            .unwrap()
            .contains("示例")
    );
    c.feed(
        entered(12000, "G1_town", TOWN).as_bytes(),
        true,
        12000,
        &mut e,
        12000,
    );
    assert_eq!(alerts(&e.update(State, 20)), 1);
    c.feed(
        entered(21000, "G1_11", FIELD).as_bytes(),
        true,
        21000,
        &mut e,
        21000,
    );
    assert_eq!(e.update(State, 21).deaths, 3);
    c.feed(
        entered(22000, "G1_4", "韧木森林").as_bytes(),
        true,
        22000,
        &mut e,
        22000,
    );
    assert_eq!(e.update(State, 22).deaths, 0);
}

#[test]
fn stream_assembles_utf8_and_skips_oversize_and_stale_lines() {
    let (mut e, mut c) = fresh();
    c.feed(&vec![b'A'; LIMIT + 1], true, 10, &mut e, 10);
    c.feed(b"\n\xff\xfe\n", true, 20, &mut e, 20);
    let l = line(500, ": 你得到了 2 点天赋点数。");
    for b in l.as_bytes() {
        c.feed(&[*b], true, 500, &mut e, 500);
    }
    for fact in [
        ": 你得到了 2 点武器组天赋点。",
        ": 完成交易。",
        ": 取消交易。",
        ": 鉴定了 7 件物品",
    ] {
        c.feed(line(501, fact).as_bytes(), true, 502, &mut e, 502);
    }
    let s = e.update(State, 2);
    assert_eq!(s.sensing.events, 5);
    assert_eq!(s.reward, "unsure");
    assert_eq!(s.trace.len(), 5);
    e.update(Pending, 3);
    c.feed(
        entered(900, "G1_town", TOWN).as_bytes(),
        true,
        24000,
        &mut e,
        5000,
    );
    assert_eq!(alerts(&e.update(State, 20)), 0);
    assert!(e.update(State, 21).sensing.historical);
}

#[test]
fn tail_reconnects_without_replaying_even_on_same_length_rewrite() {
    let (mut e, _) = fresh();
    let path = env::temp_dir().join(format!(
        "campfire-synthetic-{}-{}.txt",
        std::process::id(),
        uptime()
    ));
    let mut w = Watcher {
        startup: true,
        path: path.clone(),
        cursor: None,
        next: 0,
        enabled: true,
    };
    let town = entered(uptime(), "G1_town", TOWN);
    w.poll(&mut e, 0, true);
    assert_eq!(e.update(State, 0).sensing.status, "missing");
    fs::write(&path, &town).unwrap();
    w.poll(&mut e, 100, true);
    assert!(e.update_ms(State, 100).sensing.historical);
    fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(town.as_bytes())
        .unwrap();
    w.poll(&mut e, 500, true);
    assert_eq!(e.update_ms(State, 500).location, "town");
    fs::write(&path, town.repeat(2).replace("1.45", "9.55")).unwrap();
    w.poll(&mut e, 600, true);
    let s = e.update_ms(State, 600);
    assert_eq!(s.sensing.events, 1);
    assert_eq!(s.location, "unknown");
    fs::write(&path, "").unwrap();
    w.poll(&mut e, 700, true);
    assert!(e.update_ms(State, 700).sensing.area.is_empty());
    w.enable(false);
    w.poll(&mut e, 800, true);
    fs::write(&path, &town).unwrap();
    assert_eq!(e.update_ms(State, 801).sensing.status, "paused");
    w.enable(true);
    w.poll(&mut e, 900, true);
    assert_eq!(e.update_ms(State, 900).location, "unknown");
    fs::remove_file(path).unwrap();
}
