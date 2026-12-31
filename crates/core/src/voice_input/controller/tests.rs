//! Controller tests own no device handle and never create a window.
use super::*;
use campfire_protocol::voice_input::{LocalAction, Target};
use std::sync::mpsc::SyncSender;

const A: &str = "1:2:3";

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
