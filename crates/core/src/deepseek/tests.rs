use super::*;

#[test]
fn guide_and_player_content_expire_independently() {
    let mut c = Conversation::default();
    c.start("旧问题", None, 1);
    c.complete("旧回答", 10);
    c.coach(
        crate::journal::CoachLine::template("攻略", "刚才的问题"),
        590_010,
    );
    c.expire(600_011);
    assert_eq!(c.len(), 0);
    assert_eq!(c.label(), "攻略");
    c.start("短答", None, 616_010);
    let p = c.messages(String::new(), "短答");
    assert_eq!(p.len(), 3);
    assert_eq!(p[1]["content"], "刚才的问题");
    c.complete("答", 616_012);
    c.expire(1_216_011);
    assert_eq!(c.len(), 1);
    c.expire(1_216_012);
    assert_eq!(c.len(), 0);
    assert_eq!(c.label(), "");
}

#[test]
fn never_repeat_or_replay_pending_cancelled_or_old_messages() {
    let mut c = Conversation::default();
    for i in 0..5 {
        c.start(&format!("提问{i}"), Some("克斯"), 2 * i);
        c.complete(&format!("回答{i}"), 2 * i + 1);
    }
    assert_eq!(c.len(), 3);
    c.start("已取消", None, 100);
    c.cancel();
    c.complete("迟到", 101);
    c.start("当前句", None, 110);
    let p = c.messages(String::new(), "当前句");
    assert_eq!(p.len(), 8);
    assert_eq!(p[1]["content"], "提问2");
    assert_eq!(p[6]["content"], "回答4");
    assert_eq!(p[7]["content"], "当前句");
    assert_eq!(p.iter().filter(|m| m["content"] == "当前句").count(), 1);
    c.cancel();
    c.start("换个话题，怎么洗词缀", None, 111);
    assert_eq!(c.len(), 0);
    for i in 0..5 {
        c.start(&"文".repeat(310), None, 200 + i);
        c.complete(&"字".repeat(960), 210 + i);
    }
    assert_eq!(c.len(), 1);
}

#[test]
fn an_alert_while_waiting_follows_the_pending_turn() {
    let mut c = Conversation::default();
    c.start("上一问", None, 10);
    c.coach(crate::journal::CoachLine::template("攻略", "新问题"), 11);
    c.complete("上一答", 12);
    c.start("这一问", None, 13);
    let p = c.messages(String::new(), "这一问");
    assert_eq!(p[1]["role"], "user");
    assert_eq!(p[2]["content"], "上一答");
    assert_eq!(p[3]["content"], "新问题");
    assert_eq!(p[4]["content"], "这一问");
}
#[test]
fn narrow_prompt_never_inherits_history() {
    let question = "如何选择靴子";
    let text = prompt(question, "测试游戏", Some("克斯"), false, 3, None);
    let p: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(p["messages"].as_array().unwrap().len(), 2);
    assert_eq!(p["messages"][1]["content"], question);
    assert_eq!(p["model"], "deepseek-flash");
    assert_eq!(p["thinking"]["type"], "disabled");
    assert!(text.contains("克斯"));
    assert!(!prompt(question, "测试游戏", None, false, 0, None).contains("当前地图"));
}

#[test]
fn missing_or_corrupt_key_stays_local() {
    let dir = std::env::temp_dir().join(format!("bad-dpapi-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut cloud = Cloud::default();
    cloud.attach(&dir);
    let change = || Change {
        operation: Operation::Enable,
        sealed: Vec::new(),
    };
    cloud.configure(change());
    assert_eq!(cloud.status, "missing");
    let file = dir.join("deepseek.dpapi");
    fs::write(&file, b"not-a-secret").unwrap();
    cloud.attach(&dir);
    cloud.configure(change());
    assert_eq!(cloud.status, "storage");
    assert!(!cloud.enabled);
    cloud.configure(Change {
        operation: Operation::Delete,
        sealed: Vec::new(),
    });
    assert!(!file.exists());
    fs::remove_dir(&dir).unwrap();
}
