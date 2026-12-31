//! Explicitly opt-in offline regression. Fixed synthetic inputs only.
//! No call chain here can open an audio endpoint.
use super::*;
use std::{fs, path::PathBuf, time::Instant};

pub(super) fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools/voice")
}

#[test]
fn five_minutes_of_digital_silence_never_call_the_decoder() {
    let mut gate = gate::Gate::new(campfire_protocol::voice_input::Wake::Campfire);
    for _ in 0..50 * 300 {
        assert!(
            gate.push(&[0; gate::FRAME], |_| unreachable!("silent decode"))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
#[ignore = "resource sampling: real worker, synthetic silence only"]
fn resource_probe() {
    use std::{thread::sleep, time::Duration};
    use worker::{Update, Worker};
    let phase = |name: &str| fs::write(root().join("resource-phase.txt"), name).unwrap();
    assert!(!Worker::active());
    phase("off");
    sleep(Duration::from_secs(1));
    phase("loading");
    let begin = Instant::now();
    let model = Worker::start(
        root().join("voice-pack"),
        campfire_protocol::voice_input::Wake::Campfire,
    )
    .unwrap();
    match model.results.recv_timeout(Duration::from_secs(35)) {
        Ok(Update::Loaded) => eprintln!("verified and loaded in {:?}", begin.elapsed()),
        Ok(Update::Failed(why)) => panic!("{why}"),
        _ => panic!("did not load"),
    }
    phase("silent");
    for _ in 0..160 {
        assert!(model.accept([0; gate::FRAME]));
        sleep(Duration::from_millis(20));
    }
    assert!(model.results.try_recv().is_err());
    phase("closing");
    drop(model);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Worker::active() && Instant::now() < deadline {
        sleep(Duration::from_millis(10))
    }
    assert!(!Worker::active());
    phase("released");
    sleep(Duration::from_secs(2));
}
pub(super) fn pcm(name: &str) -> Vec<i16> {
    let data = fs::read(root().join("fixtures").join(format!("{name}.wav"))).unwrap();
    assert_eq!(&data[..4], b"RIFF");
    assert_eq!(&data[20..28], &[1, 0, 1, 0, 128, 62, 0, 0]);
    assert_eq!(&data[34..36], &[16, 0]);
    let offset = data.windows(4).position(|s| s == b"data").unwrap() + 8;
    let n = u32::from_le_bytes(data[offset - 4..offset].try_into().unwrap()) as usize;
    data[offset..offset + n]
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect()
}

#[test]
#[ignore = "synthetic WAV replay only, requires verified offline pack"]
fn listen_synthetic() {
    let clock = Instant::now();
    let detector = sense::Sense::open(&root().join("voice-pack")).unwrap();
    eprintln!("model ready {:?}", clock.elapsed());
    let mut gate = gate::Gate::new(campfire_protocol::voice_input::Wake::Campfire);
    for name in [
        "wake",
        "query",
        "todo",
        "pine",
        "continuous",
        "pin",
        "shortpin",
        "close",
        "memo",
        "look",
        "peer",
        "wife",
        "quoted",
        "false",
        "game",
        "ambiguous",
        "danger",
        "mixture",
        "distant",
        "loud_game",
    ] {
        let signal = match name {
            "mixture" | "loud_game" => {
                let mut a = pcm("close");
                let b = pcm(if name == "mixture" { "wife" } else { "game" });
                a.resize(a.len().max(b.len()), 0);
                for (v, other) in a.iter_mut().zip(b) {
                    *v = (*v / 2) + (other / 2)
                }
                a
            }
            "distant" => pcm("shortpin").into_iter().map(|x| x / 18).collect(),
            _ => pcm(name),
        };
        let begin = Instant::now();
        let mut events = Vec::new();
        let mut text = Vec::new();
        let mut padded = vec![0; 4800];
        padded.extend_from_slice(&signal);
        padded.extend(vec![0; 16_000]);
        for frame in padded.chunks_exact(gate::FRAME) {
            if let Some(e) = gate
                .push(frame.try_into().unwrap(), |s| {
                    let t = detector.recognize(s)?;
                    text.push(t.clone());
                    Ok(t)
                })
                .unwrap()
            {
                events.push(e)
            }
        }
        eprintln!(
            "{} {}ms => {}ms: {:?} {:?}",
            name,
            signal.len() / 16,
            begin.elapsed().as_millis(),
            text,
            events
        );
        let reviewed = events
            .iter()
            .any(|event| matches!(event, gate::Event::Review(_)));
        if matches!(
            name,
            "wife" | "peer" | "quoted" | "false" | "game" | "ambiguous"
        ) {
            assert!(!reviewed, "unexpected turn {name}");
        }
        if matches!(name, "query" | "continuous") {
            assert!(reviewed, "no turn {name}")
        }
        let direct = events.iter().find_map(|event| match event {
            gate::Event::Review(t) if t.direct => t.action.as_ref(),
            _ => None,
        });
        match name {
            "todo" | "shortpin" | "close" | "memo" => {
                assert!(direct.is_some(), "no action for {name}")
            }
            _ => assert!(direct.is_none(), "unexpected action {name}"),
        }
    }
}
