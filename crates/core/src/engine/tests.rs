use super::*;
use crate::poe2::Poe2;
use Action::*;
fn game() -> Engine<Poe2> {
    Engine::new(Poe2)
}
#[test]
fn misplaced_keys_stay_out_of_history_model_and_notes() {
    let mut e = game();
    for action in [Say, Model, Note] {
        let key = "sk-test-sensitive-credential";
        let snapshot = e.update(action(format!("误贴 {key}")), 1);
        assert!(!serde_json::to_string(&snapshot).unwrap().contains(key));
        assert!(!snapshot.thinking);
        assert!(snapshot.history.last().unwrap().text.contains("拦截"));
    }
}
#[test]
fn wait_for_the_entire_eighth_second() {
    let mut e = game();
    e.update_ms(Pending, 123);
    e.update_ms(Town, 999);
    assert_eq!(e.update_ms(State, 8998).waiting, Some(1));
    assert_eq!(alerts(&e.update_ms(State, 8999)), 1);
}
#[test]
fn speech_requires_opt_in_and_can_be_cancelled() {
    let mut e = game();
    e.update(Voice(true), 0);
    e.update(Pending, 1);
    e.update(Town, 2);
    e.tick(10);
    assert!(e.speech.is_some());
    e.update(Explore, 10);
    assert!(e.speech.is_none());
}
fn alerts(s: &Snapshot) -> usize {
    s.history.iter().filter(|x| x.kind == "alert").count()
}

#[test]
fn unknown_is_not_incomplete() {
    let mut e = game();
    e.update(Explore, 0);
    e.update(Town, 15);
    assert_eq!(alerts(&e.update(State, 40)), 0);
}
#[test]
fn settles_and_does_not_repeat() {
    let mut e = game();
    e.update(Pending, 0);
    e.update(Town, 2);
    assert_eq!(e.update(State, 9).waiting, Some(1));
    e.tick(10);
    assert_eq!(alerts(&e.update(State, 11)), 1);
    e.update(Explore, 12);
    e.update(Town, 350);
    assert_eq!(alerts(&e.update(State, 360)), 1);
}
#[test]
fn leave_at_seven() {
    let mut e = game();
    e.update(Pending, 0);
    e.update(Town, 1);
    e.update(Loading, 8);
    assert_eq!(alerts(&e.update(State, 9)), 0);
    e.update(Town, 20);
    assert_eq!(alerts(&e.update(State, 28)), 1);
}
#[test]
fn superseded_or_paused() {
    for change in [Mute, Quiet, Collected, Skip, Unsure, Explore, Reset] {
        let mut e = game();
        e.update(Pending, 0);
        e.update(Town, 1);
        e.update(change, 8);
        assert_eq!(alerts(&e.update(State, 9)), 0);
    }
}
#[test]
fn explicit_request_while_muted() {
    let mut e = game();
    e.update(Mute, 0);
    let s = e.update(Say("怎么换装备".into()), 1);
    assert_eq!(s.topic, "gear");
    assert!(s.muted);
    assert_eq!(s.level, 1);
    assert_eq!(e.update(More, 2).level, 2);
    assert_eq!(e.update(Answer, 3).level, 3);
}
#[test]
fn deaths_are_local_and_expire() {
    for (time, action, count) in [(40, Explore, 1), (480, Explore, 0), (42, Loading, 0)] {
        let mut e = game();
        for t in [0, 0, 12, 25] {
            e.update(Death, t);
        }
        assert_eq!(e.update(State, 30).deaths, 3);
        e.update(action, time);
        e.update(Town, time + 1);
        assert_eq!(alerts(&e.update(State, time + 9)), count);
    }
}
#[test]
fn explicit_note_wins() {
    let mut e = game();
    e.update(Say("回城提醒我整理仓库".into()), 0);
    e.update(Pending, 1);
    e.update(Town, 2);
    let s = e.update(State, 10);
    assert!(s.note.is_empty());
    assert!(s.history.last().unwrap().text.contains("整理仓库"));
    assert_eq!(alerts(&s), 1);
    e.update(Explore, 12);
    e.update(Town, 13);
    assert_eq!(alerts(&e.update(State, 21)), 1);
    e.update(Explore, 22);
    e.update(Town, 320);
    assert_eq!(alerts(&e.update(State, 328)), 2);
}
#[test]
fn stale_or_expired() {
    let mut e = game();
    e.update(Pending, 0);
    e.update(Town, 600);
    assert_eq!(alerts(&e.update(State, 608)), 0);
    assert_eq!(e.update(State, 680).location, "unknown");
    e.update(Quiet, 700);
    assert_eq!(e.update(State, 1599).quiet_left, 1);
    assert_eq!(e.update(State, 1600).quiet_left, 0);
}
#[test]
fn rolling_budget() {
    let mut e = game();
    for (t, num) in [(0, 1), (301, 2), (602, 2), (901, 3)] {
        e.update(Explore, t);
        e.update(Note("test".into()), t);
        e.update(Town, t);
        assert_eq!(alerts(&e.update(State, t + 8)), num);
    }
}
