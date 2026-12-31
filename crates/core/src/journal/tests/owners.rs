use super::*;

fn bind(j: &mut Journal, name: &str) {
    let message = j.bind(&format!("{}:{name}", j.revision()));
    assert!(message.is_some());
}

fn key(j: &Journal) -> String {
    let owner = j.tool_profile().unwrap().0;
    assert_eq!(owner.len(), 32);
    assert!(
        owner
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert!(
        !serde_json::to_string(&j.snapshot(0))
            .unwrap()
            .contains(owner)
    );
    owner.to_owned()
}

#[test]
fn legacy_marks_are_untouched_and_owners_follow_confirmed_bindings_across_restarts() {
    let dir = profile_dir();
    let path = dir.join("poe2-progress-v3.json");
    let legacy = r#"{"profile":1,"auto_check":true,"slots":[{"crow":"done"},{"well":"pending"},{"vows":"skipped"}],"auto_switch":true,"people":{"1":{"name":"甲","class":"游侠","level":24},"2":{"name":"乙","class":"战士","level":33}}}"#;
    fs::write(&path, legacy).unwrap();
    let open = || {
        let mut j = game().journal;
        j.attach_profiles(&dir);
        assert!(!j.save_error);
        assert!(j.tool_profile().is_none());
        j
    };
    let mut j = open();
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy);
    let marks = j.save.slots.clone();
    bind(&mut j, "甲");
    let a = key(&j);
    assert_eq!(j.tool_profile().unwrap().1, Some(24));
    j.profile("2").unwrap();
    assert!(
        j.tool_profile().is_none(),
        "a fixed slot is not an identity"
    );
    bind(&mut j, "乙");
    let b = key(&j);
    assert_ne!(a, b);
    let mut j = open();
    j.login(
        crate::journal::Resume {
            pid: 11,
            login: [2; 32],
            offset: 30,
            guard: [33; 32],
            profile: None,
        },
        true,
        false,
        HashSet::new(),
        Some(("甲".into(), 24, true)),
    );
    assert_eq!(key(&j), a);
    j.session_boundary();
    assert!(j.tool_profile().is_none());
    assert!(matches!(j.down("乙", true), Recognition::Changed));
    assert_eq!(key(&j), b);
    assert!(j.peer("乙".into()));
    assert!(j.tool_profile().is_none());
    assert_eq!(open().save.slots, marks);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn delete_unlink_slot_reuse_and_same_name_never_restore_an_owner() {
    let dir = profile_dir();
    let mut j = game().journal;
    j.attach_profiles(&dir);
    bind(&mut j, "甲");
    let a = key(&j);
    j.profile("2").unwrap();
    j.save.slots[1].insert("well".to_owned(), "pending".to_owned());
    bind(&mut j, "乙");
    let b = key(&j);
    assert_eq!(
        j.delete_profile(&format!("{}:1", j.revision())),
        Some(false)
    );
    assert_eq!(key(&j), b);
    assert!(j.save.retired_keys.contains(&a));
    assert!(!j.save.retired_keys.contains(&b));
    bind(&mut j, "");
    assert!(j.save.retired_keys.contains(&b));
    assert!(j.tool_profile().is_none());
    let mut j = game().journal;
    j.attach_profiles(&dir);
    assert!(j.snapshot(0).cleanup_pending);
    bind(&mut j, "乙");
    assert_ne!(key(&j), b);
    assert_eq!(j.status("well"), "pending");
    j.profile("new").unwrap();
    assert_eq!(j.save.profile, 1);
    bind(&mut j, "甲");
    let replacement = key(&j);
    assert_ne!(a, replacement);
    assert!(j.marks().is_empty());
    assert_eq!(j.delete_profile(&format!("{}:1", j.revision())), Some(true));
    assert!(j.tool_profile().is_none());
    assert_eq!(j.save.retired_keys.len(), 3);
    let snapshot = serde_json::to_string(&j.snapshot(0)).unwrap();
    assert!(![a, b, replacement].iter().any(|old| snapshot.contains(old)));
    fs::remove_file(dir.join("poe2-progress-v3.json")).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn cleanup_retries_locked_files_and_failed_acknowledgements_without_touching_a_new_binding() {
    let dir = profile_dir();
    let path = dir.join("poe2-progress-v3.json");
    let mut j = game().journal;
    j.attach_profiles(&dir);
    bind(&mut j, "甲");
    let retired = key(&j);
    bind(&mut j, "");
    j.sweep_retired(100, |id| {
        assert_eq!(id, retired);
        false
    });
    assert!(j.cleanup_pending());
    bind(&mut j, "甲");
    let active = key(&j);
    assert_ne!(active, retired);
    j.sweep_retired(4999, |_| panic!("retry before backoff"));
    let lock = path.with_extension("json.tmp");
    fs::create_dir(&lock).unwrap();
    j.sweep_retired(5100, |id| {
        assert_eq!(id, retired);
        true
    });
    assert!(j.cleanup_pending());
    assert_eq!(key(&j), active);
    fs::remove_dir(lock).unwrap();
    let mut restarted = game().journal;
    restarted.attach_profiles(&dir);
    assert!(restarted.cleanup_pending());
    restarted.sweep_retired(0, |id| {
        assert_eq!(id, retired);
        true
    });
    assert!(!restarted.cleanup_pending());
    let mut final_run = game().journal;
    final_run.attach_profiles(&dir);
    final_run.sweep_retired(0, |_| panic!("retirement already acknowledged"));
    bind(&mut final_run, "甲");
    assert_eq!(key(&final_run), active);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn a_failed_write_cannot_grant_or_revoke_an_owner() {
    let dir = profile_dir();
    let path = dir.join("poe2-progress-v3.json");
    let lock = path.with_extension("json.tmp");
    let mut j = game().journal;
    j.attach_profiles(&dir);
    bind(&mut j, "甲");
    let a = key(&j);
    let saved = fs::read(&path).unwrap();
    fs::create_dir(&lock).unwrap();
    assert!(j.bind(&format!("{}:", j.revision())).is_none());
    assert!(j.delete_profile(&format!("{}:1", j.revision())).is_none());
    assert!(j.save_error && j.tool_profile().is_none() && j.save.retired_keys.is_empty());
    assert_eq!(j.name(), "甲");
    assert_eq!(fs::read(&path).unwrap(), saved);
    fs::remove_dir(lock).unwrap();
    bind(&mut j, "甲");
    assert_eq!(key(&j), a);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn malformed_or_aliased_owner_metadata_never_falls_back_or_gets_rewritten() {
    let dir = profile_dir();
    let path = dir.join("poe2-progress-v3.json");
    let id = "26273bd326273bd326273bd326273bd3";
    for (keys, retired) in [
        (serde_json::json!({"1":"../oops"}), serde_json::json!([])),
        (serde_json::json!({"1":id,"2":id}), serde_json::json!([])),
        (serde_json::json!({"1":id}), serde_json::json!([id])),
        (serde_json::json!({"3":id}), serde_json::json!([])),
    ] {
        let json = serde_json::json!({"profile":1,"auto_check":true,"slots":[{},{},{}],
            "people":{"1":{"name":"甲","class":"","level":0},"2":{"name":"乙","class":"","level":0}},
            "local_keys":keys,"retired_keys":retired}).to_string();
        fs::write(&path, &json).unwrap();
        let mut j = game().journal;
        j.attach_profiles(&dir);
        assert!(j.unreadable && j.tool_profile().is_none());
        j.persist();
        assert_eq!(fs::read_to_string(&path).unwrap(), json);
    }
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
