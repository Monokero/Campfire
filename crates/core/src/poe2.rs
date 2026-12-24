//! PoE2 CN adapter. Game-specific syntax stays on this side of the engine.
pub mod log;
pub mod watch;
use crate::engine::{Adapter, Topic};
use crate::journal::Atlas;
use campfire_protocol::Action;
use std::sync::LazyLock;

static ATLAS: LazyLock<Atlas> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../data/poe2-cn.json"))
        .expect("validated embedded atlas")
});

pub struct Poe2;

impl Adapter for Poe2 {
    fn atlas(&self) -> &'static Atlas {
        &ATLAS
    }
    fn name(&self) -> &'static str {
        "流放之路：降临 · 国服"
    }

    fn parse(&self, input: &str) -> Option<Action> {
        use Action::*;
        let s = input.trim().trim_end_matches(['。', '！', '!', '？', '?']);
        if let Some(note) = s
            .strip_prefix("回城提醒我")
            .or_else(|| s.strip_prefix("回城记得"))
        {
            return Some(Note(note.trim().to_owned()));
        }
        Some(match s {
            "进图" | "我进图了" | "出发" | "我在野外" => Explore,
            "回城" | "我回城了" | "回城了" | "回来了" => Town,
            "读图" | "换图" | "换图了" => Loading,
            "又死了" | "我死了" | "阵亡" | "又没了" => Death,
            "已领" | "已经领了" | "我拿了" | "拿了" | "领了" => Collected,
            "没领" | "我没拿" | "未领" | "还没领" => Pending,
            "我想自己试试" | "我自己试试" | "安静" | "先别说了" => Quiet,
            "继续" | "恢复" | "恢复提醒" => Resume,
            "再提示一点" | "下一步" | "然后呢" => More,
            "告诉我答案" | "直接说" | "直接告诉我" => Answer,
            "帮我看看" | "提示" | "帮帮我" => Hint,
            _ => return None,
        })
    }

    fn topic(&self, text: &str) -> Option<Topic> {
        let any = |words: &[&str]| words.iter().any(|w| text.contains(w));
        if any(&["死", "秒", "伤害", "暴毙", "回放", "防御", "复盘", "抗性"]) {
            Some(Topic::Death)
        } else if any(&[
            "装备", "戒指", "换装", "词缀", "武器", "护甲", "手套", "买", "项链",
        ]) {
            Some(Topic::Gear)
        } else if any(&["支线", "地图", "天赋", "奖励", "漏", "任务", "精魂"]) {
            Some(Topic::Reward)
        } else {
            None
        }
    }

    fn teach(&self, topic: Topic, level: u8, completed: bool) -> &'static str {
        match (topic, level) {
            (Topic::Reward, _) if completed => {
                "这项奖励已经划掉了。要核对另一项，可以先把它标成「待核对」。"
            }
            (Topic::Reward, 1) => {
                "先别急着跑回去。打开任务清单，看看刚才那张图的支线显示什么状态？"
            }
            (Topic::Reward, 2) => {
                "先看奖励一栏。有没有永久天赋、精魂或抗性奖励，对应的任务却还没完成？"
            }
            (Topic::Reward, _) => {
                "对照任务状态和实际奖励。已领取就划掉，确认没领再按任务条件回去。单靠进过地图，没法判断你漏了什么。"
            }
            (Topic::Death, 1) => "先看死亡回放。掉血最猛的那一下，主要是什么类型的伤害？",
            (Topic::Death, 2) => {
                "把那种伤害的减免和其他几项对比一下。最近换过的装备，会不会刚好少了这项防御？"
            }
            (Topic::Death, _) => {
                "先核对回放和对应防御，再只换一件装备重试。没有回放数据，我不能断定死因。"
            }
            (Topic::Gear, 1) => "旧装备帮你补了什么？挑一条换下它之后最舍不得丢的属性。",
            (Topic::Gear, 2) => "对比两件的抗性和属性需求。换完之后，原来的技能还都能用吗？",
            (Topic::Gear, _) => {
                "先保住技能需求和关键防御，再比较输出。用同一份 PoB2 配置只换这一件，才看得清净收益。"
            }
        }
    }
}
