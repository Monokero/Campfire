use super::*;
use crate::poe2::Poe2;
use Action::*;
fn game() -> Engine<Poe2> {
    Engine::new(Poe2)
}
#[cfg(windows)]
#[test]
fn advisor_review_uses_the_command_parsers_and_is_read_only() {
    use campfire_protocol::chat::{Command, Operation};
    let e = game();
    let review = |text: &str, scope: String| {
        e.review_local(&Action::Chat(Command {
            revision: e.threads.revision,
            operation: Operation::Review {
                scope,
                text: text.to_string(),
            },
        }))
    };
    for text in [
        "回城提醒我去论坛查一下火焰攻略",
        "回城记得去论坛查一下火焰攻略",
        "回城记得不要联网查攻略！",
        "记一下，去论坛查攻略",
        "帮我记一下去攻略站搜双持",
        "这张图还有什么没做？",
        "这张地图还有什么没拿？",
        "当前地图还有什么没做",
        "看看装备",
        "看刚复制的装备",
        "帮我看看我刚复制的这件装备",
        "贴右边",
        "贴到左边",
        "把刚才那条贴上去",
        "把这三条属性留下",
        "留下这三条属性",
        "贴出下一步",
        "下一步追什么？",
        "把我接下来要追的三个属性贴在右边",
        "贴出目标属性",
        "收起来",
        "全部收起来",
        "把刚才那个收起来",
        "进图",
        "我进图了",
        "出发",
        "我在野外",
        "回城",
        "我回城了",
        "回城了",
        "回来了",
        "读图",
        "换图",
        "换图了",
        "又死了",
        "我死了",
        "阵亡",
        "又没了",
        "已领",
        "已经领了",
        "我拿了",
        "拿了",
        "领了",
        "没领",
        "我没拿",
        "未领",
        "还没领",
        "我想自己试试",
        "我自己试试",
        "安静",
        "先别说了",
        "继续",
        "恢复",
        "恢复提醒",
        "再提示一点",
        "下一步",
        "然后呢",
        "告诉我答案",
        "直接说",
        "直接告诉我",
        "帮我看看",
        "提示",
        "帮帮我",
    ] {
        assert_eq!(review(text, e.scene_scope()), Some(true), "{text}");
    }
    for text in [
        "帮我去论坛查攻略",
        "不要贴右边",
        "贴右边？",
        "别贴出下一步",
        "贴出目标属性？",
        "攻略里写了回城记得搜论坛",
        "不要帮我记一下去论坛查攻略",
        "帮我看看刚才论坛的装备攻略",
    ] {
        assert_eq!(review(text, e.scene_scope()), Some(false), "{text}");
    }
    assert_eq!(review("已领", "expired".into()), None);
    assert!(e.note.is_empty() && e.history.len() == 1);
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

mod chat_tests {
    use super::*;
    use campfire_protocol::chat::{Command, Operation};

    fn issue(e: &mut Engine<Poe2>, op: Operation, now: u64) -> Snapshot {
        let revision = e.chat_state(None).revision;
        e.update(
            Chat(Command {
                revision,
                operation: op,
            }),
            now,
        )
    }

    #[test]
    fn switch_preserves_local_guidance_but_not_another_chats_target() {
        let mut e = game();
        let first = e.update(Clue("hunting-ritual".into()), 1);
        let a = first.chat.unwrap();
        assert_eq!(first.campaign.focus, "hunting-ritual");
        let b = issue(&mut e, Operation::New, 2);
        assert!(b.chat.unwrap().empty);
        assert!(b.campaign.focus.is_empty());
        assert_eq!(b.level, 0);
        e.update(Say("换戒指要看什么？".into()), 3);
        let restored = issue(&mut e, Operation::Open { id: a.active }, 4);
        assert_eq!(restored.campaign.focus, "hunting-ritual");
        assert_eq!(restored.level, first.level);
        let old = e.update(
            Chat(Command {
                revision: a.revision,
                operation: Operation::Say {
                    text: "旧窗口不应转发".into(),
                },
            }),
            5,
        );
        assert_eq!(old.history.len(), first.history.len());
        let hint = issue(&mut e, Operation::More, 6);
        assert_eq!(hint.level, 2);
        assert!(
            hint.history
                .iter()
                .all(|entry| !entry.text.contains("换戒指"))
        );
        assert!(hint.campaign.marks.is_empty());
    }

    #[test]
    fn detached_context_expires_and_cannot_be_recreated_from_display_entries() {
        let mut e = game();
        e.update(Clue("hunting-ritual".into()), 1);
        let a = e.chat_state(None).active;
        e.cloud.dialogue.start("虚构预授权对话", None, 1000);
        e.cloud.dialogue.complete("虚构预授权回复", 1001);
        issue(&mut e, Operation::New, 2);
        assert_eq!(e.cloud.dialogue.len(), 0);
        e.tick(602);
        let old = issue(&mut e, Operation::Open { id: a }, 603);
        assert!(!old.chat.unwrap().empty);
        assert_eq!(e.cloud.dialogue.len(), 0);
        assert!(e.cloud.dialogue.label().is_empty());
        assert!(e.ollama_history.is_empty());
    }

    #[test]
    fn losing_the_source_clears_model_context_even_for_an_unbound_slot() {
        let mut e = game();
        e.source("watching", 0);
        e.update(Clue("hunting-ritual".into()), 1);
        let id = e.chat_state(None).active;
        e.cloud.dialogue.start("模拟旧话题", None, 1000);
        e.cloud.dialogue.complete("模拟答复", 1001);
        e.ollama_history = e.history.clone();
        issue(&mut e, Operation::New, 2);
        e.update(Say("换戒指要看什么？".into()), 3);
        e.cloud.dialogue.start("模拟新话题", None, 3000);
        e.cloud.dialogue.complete("模拟答复", 3001);
        e.ollama_history = e.history.clone();
        e.source("paused", 4000);
        assert!(e.ollama_history.is_empty());
        assert_eq!(e.cloud.dialogue.len(), 0);
        let restored = issue(&mut e, Operation::Open { id }, 5);
        assert_eq!(restored.chat.unwrap().active, id);
        assert!(e.ollama_history.is_empty());
        assert_eq!(e.cloud.dialogue.len(), 0);
    }

    #[test]
    fn archived_results_are_bounded_and_cleared_with_the_player() {
        let mut e = game();
        for i in 1..=15 {
            issue(
                &mut e,
                Operation::Say {
                    text: format!("话题-{i:02}"),
                },
                i,
            );
            if i < 15 {
                issue(&mut e, Operation::New, i);
            }
        }
        assert_eq!(e.chat_state(Some(String::new())).results.unwrap().len(), 12);
        assert!(
            e.chat_state(Some("话题-01".into()))
                .results
                .unwrap()
                .is_empty()
        );
        let results = issue(
            &mut e,
            Operation::Find {
                text: "话题-04".into(),
            },
            15,
        );
        let list = results.chat.unwrap().results.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "话题-04");
        assert!(e.update(State, 16).chat.unwrap().results.is_none());
        e.update(Profile("2".into()), 17);
        assert!(
            e.chat_state(Some(String::new()))
                .results
                .unwrap()
                .is_empty()
        );
        assert!(e.chat_state(None).empty);
    }
}
