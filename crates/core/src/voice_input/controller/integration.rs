//! Exercise actual offline recognition, the opt-in gate, controller, game
//! queries and hidden Win32 renderer. Only the source material, microphone
//! and game foreground are simulated. No workbench or clipboard is needed.
use super::*;
use crate::{
    engine::{Engine, Signal},
    overlay::Mode,
    perception,
    pins::{Pins, Side},
    poe2::Poe2,
    voice_input::{gate, replay},
};
use campfire_protocol::Action;
use std::fs;

fn utterance(
    controller: &mut Controller,
    fixture: &str,
    engine: &Engine<Poe2>,
    tools: &crate::engine::LocalTools<'_>,
) -> bool {
    let clock = Instant::now();
    let mut frames = vec![0; 4800];
    frames.extend(replay::pcm(fixture));
    frames.extend(vec![0; 16_000]);
    let mut frames = frames.as_chunks::<{ gate::FRAME }>().0.iter();
    let mut routed = false;
    let mut chunk = frames.next();
    while clock.elapsed() < Duration::from_secs(12) {
        if let Some(frame) = chunk
            && controller.worker.as_ref().unwrap().accept(*frame)
        {
            chunk = frames.next();
        }
        controller.tick(&engine.scene_scope(), true, false, |intent| {
            let result = engine.local_tool(intent, tools, 5000, true);
            routed = result.is_ok();
            routed
        });
        if routed || controller.pending.is_some() {
            eprintln!(
                "synthetic {fixture} → {:?}, routed={routed}",
                controller.phase
            );
            return routed;
        }
        thread::sleep(Duration::from_millis(2));
    }
    panic!("no recognized turn for {fixture}");
}

#[test]
#[ignore = "requires offline voice pack and fixed synthetic WAVs"]
fn offline_voice_to_native_window() {
    let dir = replay::root().join(format!("hidden-panels-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let pins = Pins::start(Mode::Hidden, &dir).unwrap();
    let mut engine = Engine::new(Poe2);
    engine.journal.attach_profiles(&dir);
    engine.source("watching", 0);
    let rev = engine.journal.revision();
    engine.update(Action::BindProfile(format!("{rev}:模拟旅者")), 1);
    engine.observe(
        Signal::Zone {
            id: "G2_4_1".into(),
            name: "克斯".into(),
            level: 21,
            safe: false,
            at: "2026/12/19 10:00:00".into(),
        },
        true,
        2000,
    );
    let baseline = engine.update(Action::Say("换戒指要看什么？".into()), 3);
    let answer = &baseline.history.last().unwrap().text;
    assert_eq!(engine.checklist_summary(3000).0, "ready");
    let scope = engine.scene_scope();
    pins.sync(&scope);
    let items = perception::Controller::new(false);
    items.sync(&scope);
    let builds = crate::builds::Controller::new(&dir);
    let (owner, level) = engine
        .journal
        .tool_profile()
        .expect("persisted synthetic binding");
    builds.sync(&scope, Some(owner), level);
    builds.synthetic_route(&scope);
    // Leave this topic and reopen the actual saved route, rather than
    // supplying an injected hint in place of a character's persisted state.
    builds.sync("other:1:2:0", None, None);
    assert!(builds.next_hint(&scope).is_none());
    builds.sync(&scope, Some(owner), level);
    let tools = crate::engine::LocalTools {
        pins: Some(&pins),
        items: &items,
        builds: Some(&builds),
    };
    let mut c = Controller::new(true);
    c.scope = scope.clone();
    let worker = Worker::start(replay::root().join("voice-pack"), Wake::Campfire).unwrap();
    match worker
        .results
        .recv_timeout(Duration::from_secs(35))
        .unwrap()
    {
        Update::Loaded => {}
        Update::Failed(why) => panic!("{why}"),
        _ => panic!("bad worker state"),
    }
    c.worker = Some(worker);
    c.device = Some(mic::Device::standin());
    c.commands = true;
    c.phase = Phase::Waiting;
    assert!(utterance(&mut c, "shortpin", &engine, &tools));
    let one = pins.replay_frame(false);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].0, Side::Right);
    assert_eq!(one[0].1, *answer);
    assert!(utterance(&mut c, "todo", &engine, &tools));
    let two = pins.replay_frame(true);
    assert_eq!(two.len(), 2);
    assert!(
        two[1].1.contains("女王") && two[1].1.contains("遗物"),
        "{two:?}"
    );
    let status = engine.update(Action::State, 5);
    assert_eq!(status.history.len(), baseline.history.len());
    assert_eq!(status.campaign.marks, baseline.campaign.marks);
    assert!(engine.speech.is_none() && !status.thinking);
    let old = engine.map_epoch();
    engine.observe(Signal::Travel, true, 6000);
    assert_ne!(engine.map_epoch(), old);
    pins.dismiss_hint();
    assert_eq!(pins.replay_frame(false), one);
    assert!(utterance(&mut c, "close", &engine, &tools));
    assert!(pins.replay_frame(false).is_empty());
    let mut speak = |fixture| assert!(utterance(&mut c, fixture, &engine, &tools));
    speak("item");
    assert!(pins.replay_frame(false)[0].1.contains("Alt+Q"));
    let sample = "稀有度: 稀有\n测试靴\n铁靴\n--------\n护甲: 145\n移动速度提高 30%\n火焰抗性 +37 (36-40)%\n+90 最大生命";
    let expected = "已收到「测试靴」\n移动速度提高 30%\n最大生命 90\n火焰抗性 37%";
    assert!(items.synthetic_handoff(&scope, sample));
    pins.hint(&scope, &items.take_hint(&scope).unwrap())
        .unwrap();
    speak("three");
    pins.dismiss_hint();
    assert!(
        pins.replay_frame(false).is_empty(),
        "receipt is not a review"
    );
    speak("item");
    let toast = pins.replay_capture(Some("voice-item"));
    assert_eq!(toast, vec![(Side::Right, expected.into())]);
    speak("three");
    pins.dismiss_hint();
    assert_eq!(pins.replay_capture(Some("voice-kept")), toast);
    speak("hide");
    assert!(pins.replay_frame(false).is_empty());

    let select = |rows| {
        items.request(
            &scope,
            campfire_protocol::perception::Control::Select {
                leases: vec![items.signal().unwrap().id],
                rows,
            },
        )
    };
    select(vec!["护甲 145".into()]);
    speak("three");
    pins.dismiss_hint();
    assert!(
        pins.replay_frame(false).is_empty(),
        "no filling partial choices"
    );
    let rows = vec![
        "护甲 145".into(),
        "最大生命 90".into(),
        "火焰抗性 37%".into(),
    ];
    select(rows.clone());
    speak("buildNext");
    let next = pins.replay_capture(Some("voice-next"));
    assert_eq!(next, vec![(Side::Right, builds.next_hint(&scope).unwrap())]);
    assert!(next[0].1.contains("先点天赋甲"));
    speak("hide");
    speak("buildTargets");
    let targets = pins.replay_capture(Some("voice-goals"));
    assert_eq!(
        targets,
        vec![(Side::Right, builds.attributes_hint(&scope).unwrap())]
    );
    assert!(targets[0].1.contains("共 3 项") && targets[0].1.contains("火焰抗性 75%"));
    assert!(!targets[0].1.contains("37%"));
    speak("hide");
    speak("three");
    pins.dismiss_hint();
    assert_eq!(
        pins.replay_frame(false),
        vec![(Side::Right, rows.join("\n"))]
    );
    speak("hide");
    assert!(items.synthetic_handoff(&scope, sample));
    speak("item");
    items.expire_handoff(&scope);
    speak("item");
    assert!(pins.replay_frame(false)[0].1.contains("已过期"));
    speak("three");
    pins.dismiss_hint();
    assert!(pins.replay_frame(false).is_empty(), "expired handoff");
    assert!(items.synthetic_handoff(&scope, sample));
    speak("item");
    items.sync("1:2:3:4");
    items.sync(&scope);
    speak("three");
    pins.dismiss_hint();
    assert!(
        pins.replay_frame(false).is_empty(),
        "scope left and reentered"
    );
    let after = engine.update(Action::State, 8);
    assert_eq!(after.history.len(), baseline.history.len());
    assert_eq!(after.campaign.marks, baseline.campaign.marks);
    assert!(engine.speech.is_none() && !after.thinking);
    assert!(!utterance(&mut c, "continuous", &engine, &tools));
    assert!(c.request(&scope, Control::Review).draft.is_some());
    assert!(c.device.is_none() && pins.replay_frame(false).is_empty());
    c.stop();
    drop(pins);
    drop(builds);
    fs::remove_dir_all(dir).unwrap();
}
