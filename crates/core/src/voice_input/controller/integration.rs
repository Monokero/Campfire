//! Exercise actual offline recognition, the opt-in gate, controller, game
//! queries and hidden Win32 renderer. Only microphone and foreground are fake.
use super::*;
use crate::{
    engine::{Engine, Signal},
    overlay::Mode,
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
    pins: &Pins,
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
            let result = engine.local_tool(intent, Some(pins), 5000, true);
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
    assert!(utterance(&mut c, "shortpin", &engine, &pins));
    let one = pins.replay_frame(false);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].0, Side::Right);
    assert_eq!(one[0].1, *answer);
    assert!(utterance(&mut c, "todo", &engine, &pins));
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
    assert!(utterance(&mut c, "close", &engine, &pins));
    assert!(pins.replay_frame(false).is_empty());
    assert!(!utterance(&mut c, "continuous", &engine, &pins));
    assert!(c.request(&scope, Control::Review).draft.is_some());
    assert!(c.device.is_none() && pins.replay_frame(false).is_empty());
    c.stop();
    drop(pins);
    fs::remove_dir(dir).unwrap();
}
