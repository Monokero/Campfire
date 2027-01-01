//! Controller tests own no device handle and never create a window.
use super::*;
use campfire_protocol::voice_input::{LocalAction, Target};
use std::sync::mpsc::SyncSender;

const A: &str = "1:2:3";

#[test]
fn only_an_install_failure_can_be_cleared_by_a_new_offline_pack() {
    let mut c = Controller::new(true);
    c.tick(A, false, false, |_| unreachable!());
    for msg in [
        "设备不可用",
        "加载本地模型失败",
        "语音包校验未通过，请重新安装。 [V-HASH]",
    ] {
        c.fail(msg);
        let status = c.request(A, Control::Review);
        assert_eq!(status.phase, Phase::Error);
        assert_eq!(status.hint, msg);
        assert!(!status.install_failed);
        assert!(c.recovery.is_none() && c.installing.is_none() && c.device.is_none());
    }
    c.recovery = Some(Recovery {
        seen: None,
        checked: None,
        invalid: false,
    });
    assert!(c.status(false).install_failed);
    assert!(!c.error(CHANGED).install_failed);
    c.off(CLOSED);
    assert!(!c.status(false).install_failed);
}

#[test]
#[ignore = "explicit isolated archive fixture, see scripts/voice-download-smoke.cjs"]
fn voice_download_lab() {
    use campfire_protocol::voice_input::{InstallPart as Part, InstallStage as Stage};
    use std::{fs, io::Write};
    let (case, root) = pack::lab::scenario();
    let mut log = fs::File::create_new(root.join("progress.jsonl")).unwrap();
    let mut controller = Controller::new(true);
    let b = "2:2:4:7";
    let mut scope = A;
    controller.tick(scope, false, false, |_| unreachable!());
    if case == "preserve" {
        pack::lab::run_case("normal", &root, &pack::Task::new()).unwrap();
    }
    let run = |c: &mut Controller, case: &str| {
        if case == "online" {
            assert_eq!(
                c.request(&c.scope.clone(), Control::Install).phase,
                Phase::Installing
            )
        } else {
            let name = case.to_owned();
            let dir = root.clone();
            c.begin(move |task| pack::lab::run_case(&name, &dir, task))
        }
    };
    let mut round = 0;
    let mut examined = false;
    loop {
        run(&mut controller, if round == 0 { &case } else { "normal" });
        assert_eq!(
            controller.request(scope, Control::Install).phase,
            Phase::Installing
        );
        let start = Instant::now();
        loop {
            controller.tick(scope, false, false, |_| unreachable!());
            let state = controller.request(scope, Control::Status);
            writeln!(log, "{}", serde_json::to_string(&state).unwrap()).unwrap();
            assert!(!state.enabled && controller.device.is_none() && controller.worker.is_none());
            if let Some(p) = state.progress {
                assert!(p.percent < 100 && p.bytes <= p.total);
                if scope == A {
                    scope = b;
                    controller.tick(scope, false, false, |_| unreachable!());
                    assert_eq!(controller.request(A, Control::CancelInstall).hint, CHANGED);
                }
                if case == "concurrent"
                    && !examined
                    && root.join("voice-download-cache/install.lock").exists()
                {
                    assert!(
                        pack::lab::run_case("normal", &root, &pack::Task::new())
                            .unwrap_err()
                            .contains("V-BUSY")
                    );
                    examined = true;
                }
                if case == "cancel"
                    && round == 0
                    && p.part == Part::Model
                    && p.stage == Stage::Downloading
                {
                    controller.request(scope, Control::CancelInstall);
                }
            }
            if state.phase != Phase::Installing {
                eprintln!(
                    "voice QA round {round}: {:?}, installed={}, enabled={}, {}",
                    state.phase, state.installed, state.enabled, state.hint
                );
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(3670));
            thread::sleep(Duration::from_millis(100));
        }
        if round == 0 && matches!(case.as_str(), "cancel" | "cache") {
            assert!(!controller.status(false).installed);
            assert_eq!(
                controller.phase,
                if case == "cancel" {
                    Phase::Off
                } else {
                    Phase::Error
                }
            );
            round = 1;
            continue;
        }
        break;
    }
    if case == "recovery" {
        assert_eq!(controller.phase, Phase::Error);
        // A full set of file names alone cannot clear the failed state.
        let invalid = root.join("voice-pack");
        fs::create_dir(&invalid).unwrap();
        for file in [
            "model.int8.onnx",
            "tokens.txt",
            "onnxruntime.dll",
            "sherpa-onnx-c-api.dll",
            "onnxruntime_providers_shared.dll",
        ] {
            fs::write(invalid.join(file), b"broken").unwrap();
        }
        for _ in 0..50 {
            let s = controller.request(scope, Control::Status);
            assert!(s.phase == Phase::Error && !s.installed);
            if s.hint.contains("V-HASH") {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(controller.hint.contains("V-HASH"));
        fs::rename(&invalid, root.join("broken-example")).unwrap();
        let fresh = root.join("fresh");
        fs::create_dir(&fresh).unwrap();
        pack::lab::run_case("normal", &fresh, &pack::Task::new()).unwrap();
        fs::rename(fresh.join("voice-pack"), root.join("voice-pack")).unwrap();
        for _ in 0..600 {
            let s = controller.request(scope, Control::Status);
            writeln!(log, "{}", serde_json::to_string(&s).unwrap()).unwrap();
            if s.phase == Phase::Off {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    let end = controller.request(scope, Control::Status);
    assert!(!end.enabled && controller.device.is_none());
    if let Some(code) = match case.as_str() {
        "preserve" | "damaged" => Some("V-HASH"),
        "disk" => Some("V-C23"),
        "timeout" => Some("V-IDLE"),
        "offline" => Some("V-NET"),
        "http" => Some("V-H403"),
        "extract" => Some("V-TAR"),
        "bad_range" => Some("V-RANGE"),
        _ => None,
    } {
        assert_eq!(end.phase, Phase::Error);
        assert!(end.install_failed);
        assert!(end.hint.contains(code));
        assert_eq!(end.installed, case == "preserve");
    } else {
        assert_eq!(end.phase, Phase::Off, "{}", end.hint);
        assert!(!end.install_failed);
        assert!(end.installed);
    }
    if end.installed {
        pack::verify(&root.join("voice-pack")).unwrap();
    }
    if case == "concurrent" {
        assert!(examined)
    }
    if round == 1 {
        assert_eq!(
            fs::read_to_string(root.join("requests.txt"))
                .unwrap()
                .matches("Runtime")
                .count(),
            1
        )
    }
}

/// Explicit network opt-in, fresh test directory only. Never start recording.
#[test]
#[ignore = "downloads ~181 MB from upstream; requires fresh isolated test directory"]
fn install_online() {
    use super::super::sense::Sense;
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.tools/voice/download-test");
    let target = campfire_protocol::directory();
    assert_eq!(
        std::env::var("CAMPFIRE_TEST_VOICE_DOWNLOAD").as_deref(),
        Ok("1")
    );
    assert!(target.is_absolute() && !target.exists());
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(
        target.parent().unwrap().canonicalize().unwrap(),
        root.canonicalize().unwrap()
    );
    std::fs::create_dir(&target).unwrap();
    let mut c = Controller::new(true);
    c.tick(A, false, false, |_| unreachable!());
    let start = Instant::now();
    assert_eq!(c.request(A, Control::Install).phase, Phase::Installing);
    while c.phase == Phase::Installing {
        thread::sleep(Duration::from_millis(250));
        c.tick(A, false, false, |_| unreachable!());
        assert!(c.worker.is_none() && c.device.is_none());
        assert!(start.elapsed() < Duration::from_secs(1900));
    }
    let state = c.request(A, Control::Status);
    assert_eq!(state.phase, Phase::Off, "{}", state.hint);
    assert!(state.installed && !state.enabled);
    let dest = target.join("voice-pack");
    assert_eq!(pack::available(), Some(dest.clone()));
    eprintln!(
        "download, extract and verify: {:?}, opt-in still off",
        start.elapsed()
    );
    let engine = Sense::open(&dest).unwrap();
    assert!(engine.recognize(&[0; 16000]).unwrap().is_empty());
    let input = super::super::replay::pcm("shortpin");
    let mut gate = super::super::gate::Gate::new(Wake::Campfire);
    let mut audio = vec![0; 4800];
    audio.extend(input);
    audio.extend(vec![0; 16000]);
    let mut identified = false;
    for frame in audio.as_chunks::<{ super::super::gate::FRAME }>().0 {
        if let Some(Event::Review(t)) = gate.push(frame, |s| engine.recognize(s)).unwrap() {
            identified = t.direct && matches!(t.action, Some(LocalAction::Pin { .. }));
        }
    }
    assert!(identified);
    assert!(!c.request(A, Control::Status).enabled);
}

fn running(commands: bool) -> (Controller, SyncSender<Update>) {
    let mut c = Controller::new(true);
    let (worker, tx) = Worker::standin();
    c.scope = A.into();
    c.worker = Some(worker);
    c.phase = Phase::Waiting;
    c.commands = commands;
    c.device = Some(mic::Device::standin());
    (c, tx)
}
fn turn(direct: bool) -> Update {
    Update::Voice(
        1,
        Event::Review(Turn {
            text: "收起来".to_owned(),
            direct,
            action: Some(LocalAction::HidePins {
                target: Target::Last,
            }),
        }),
    )
}

#[test]
fn disabled_by_default_isolated_permission_and_closed_states() {
    let mut c = Controller::new(false);
    c.tick(A, true, false, |_| unreachable!());
    assert_eq!(c.request(A, Control::Status).phase, Phase::Off);
    for control in [
        Control::Start {
            wake: Wake::Campfire,
            commands: true,
        },
        Control::Install,
    ] {
        assert_eq!(c.request(A, control).hint, BLOCKED);
        assert!(c.device.is_none() && c.worker.is_none() && c.installing.is_none())
    }
    let (mut c, _send) = running(false);
    c.tick(A, false, false, |_| unreachable!());
    assert_eq!(c.phase, Phase::Paused);
    assert!(c.device.is_none());
    c.tick(A, true, false, |_| unreachable!()); // cfg(test) returns WinMM open failure.
    assert_eq!(c.phase, Phase::Error);
    assert!(c.hint.contains("权限"));
    assert!(c.device.is_none() && c.worker.is_none());
}

#[test]
fn context_change_focus_loss_mute_stop_all_discard_late_results() {
    for (scope, foreground, muted) in [
        (A, false, false),
        (A, true, true),
        ("2:2:3", true, false),
        ("1:3:4", true, false),
    ] {
        let (mut c, tx) = running(true);
        tx.send(turn(true)).unwrap();
        c.tick(scope, foreground, muted, |_| unreachable!());
        assert!(c.pending.is_none() && c.device.is_none());
        if !foreground {
            assert_eq!(c.worker.as_ref().unwrap().generation(), 2);
            c.device = Some(mic::Device::standin());
            tx.send(turn(true)).unwrap();
            c.tick(A, true, false, |_| unreachable!());
            assert!(c.pending.is_none())
        }
        c.stop();
        assert!(!c.status(true).enabled && !c.commands);
    }
}

#[test]
fn default_or_uncertain_requests_stay_ephemeral_and_require_current_scope() {
    for (enabled, direct) in [(false, true), (true, false)] {
        let (mut c, tx) = running(enabled);
        tx.send(turn(direct)).unwrap();
        c.tick(A, true, false, |_| unreachable!());
        assert!(c.device.is_none());
        let state = c.request(A, Control::Status);
        assert_eq!(state.phase, Phase::Ready);
        assert!(!serde_json::to_string(&state).unwrap().contains("收起来"));
        assert_eq!(
            c.request(A, Control::Review).draft.as_deref(),
            Some("收起来")
        );
        assert!(c.request("2:2:3", Control::Review).draft.is_none());
        assert_eq!(
            c.request(A, Control::Discard { id: state.id + 1 }).phase,
            Phase::Error
        );
        assert!(c.pending.is_some());
        c.pending.as_mut().unwrap().0 -= MAX_DRAFT;
        assert!(c.request(A, Control::Review).draft.is_none());
    }
}

#[test]
fn reversible_actions_only_after_double_opt_in_and_failed_route_falls_back() {
    let (mut c, tx) = running(true);
    let mut calls = 0;
    for accepted in [true, false] {
        tx.send(turn(true)).unwrap();
        c.tick(A, true, false, |action| {
            calls += 1;
            assert_eq!(
                action,
                LocalAction::HidePins {
                    target: Target::Last
                }
            );
            accepted
        });
        assert_eq!(c.pending.is_some(), !accepted);
    }
    assert_eq!(calls, 2);
    let id = c.status(false).id;
    assert_eq!(c.request(A, Control::Discard { id }).id, 0);
    assert!(c.pending.is_none());
}

#[test]
fn a_build_target_is_not_the_three_item_values_or_an_ambiguous_utterance() {
    use super::super::gate::command;
    assert_eq!(command("贴出下一步"), Some(LocalAction::BuildNext {}));
    assert_eq!(
        command("把我接下来要追的三个属性贴在右边"),
        Some(LocalAction::BuildAttributes {})
    );
    assert!(matches!(
        command("把这三条属性留下"),
        Some(LocalAction::Pin { count: Some(3), .. })
    ));
    for text in [
        "把三个属性贴在右边",
        "不要贴出下一步",
        "你问篝火下一步追什么",
        "贴出下一步吗",
        "贴出下一步然后搜索攻略",
    ] {
        assert_eq!(command(text), None);
    }
}

#[test]
fn current_map_needs_explicit_local_grammar_and_an_available_map() {
    let exact = "这张图还有什么没做";
    assert_eq!(
        super::super::gate::command(exact),
        Some(LocalAction::MapTodo {})
    );
    assert_eq!(super::super::gate::command("上张图还有什么没做"), None);
    let (mut c, tx) = running(true);
    tx.send(Update::Voice(
        1,
        Event::Review(Turn {
            text: exact.into(),
            direct: true,
            action: Some(LocalAction::MapTodo {}),
        }),
    ))
    .unwrap();
    c.tick(A, true, false, |action| {
        assert_eq!(action, LocalAction::MapTodo {});
        false
    });
    assert_eq!(c.request(A, Control::Review).draft.as_deref(), Some(exact));
}

#[test]
fn edits_are_validated_again_but_never_sent_or_executed() {
    let (mut c, tx) = running(true);
    // The controller must still hold a memo for review if the decoder
    // accidentally reports it as direct.
    tx.send(Update::Voice(
        1,
        Event::Review(Turn {
            text: "帮我记一下回程换戒指".into(),
            action: Some(LocalAction::Memo {
                text: "回程换戒指".into(),
            }),
            direct: true,
        }),
    ))
    .unwrap();
    c.tick(A, true, false, |_| unreachable!());
    let state = c.request(A, Control::Review);
    assert!(state.id > 0 && state.intent.is_some());
    let revise = |text: &str| Control::Revise {
        id: state.id,
        text: text.to_string(),
    };
    let created = c.pending.as_ref().unwrap().0;
    assert_eq!(c.request("old", revise("看看装备")).phase, Phase::Error);
    for (text, intent) in [
        (
            "帮我记一下回城换戒指",
            Some(LocalAction::Memo {
                text: "回城换戒指".into(),
            }),
        ),
        ("抗钢复制的装备", None),
        ("看刚复制的装备", Some(LocalAction::ReadItem {})),
        ("勾火把刚才那条贴在右边", None),
        (
            "篝火，把刚才那条贴在右边",
            Some(LocalAction::Pin {
                side: Some(campfire_protocol::voice_input::Side::Right),
                count: None,
            }),
        ),
        ("看看装备吗", None),
    ] {
        let checked = c.request(A, revise(text));
        assert_eq!(checked.draft.as_deref(), Some(text));
        assert_eq!(checked.intent, intent);
        assert_eq!(c.pending.as_ref().unwrap().0, created);
        assert!(!c.pending.as_ref().unwrap().1.direct);
        assert!(c.request(A, Control::Status).draft.is_none());
        c.tick(A, true, false, |_| unreachable!());
    }
    c.pending.as_mut().unwrap().0 -= MAX_DRAFT;
    assert_eq!(c.request(A, revise("看看装备")).phase, Phase::Error);
    assert!(c.pending.is_none());
}
