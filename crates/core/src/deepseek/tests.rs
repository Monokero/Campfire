use super::*;
#[test]
fn narrow_prompt_never_inherits_history() {
    let question = "如何选择靴子";
    let text = prompt(question, "测试游戏", Some("克斯"), 3);
    let p: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(p["messages"].as_array().unwrap().len(), 2);
    assert_eq!(p["messages"][1]["content"], question);
    assert_eq!(p["model"], "deepseek-flash");
    assert_eq!(p["thinking"]["type"], "disabled");
    assert!(text.contains("克斯"));
    assert!(!prompt(question, "测试游戏", None, 0).contains("当前地图"));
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
