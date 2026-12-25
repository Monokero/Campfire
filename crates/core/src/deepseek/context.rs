//! Ephemeral, opt-in conversation. Never deserialize UI history or log entries.
//! One curated coach prompt is eligible before opt-in, never a player message.
use crate::journal::CoachLine;
use serde_json::{Value, json};

const IDLE_MS: u64 = 600_000;
const MAX_PAIRS: usize = 3;
const MAX_PAIR_BYTES: usize = 4096;

struct Pair {
    question: String,
    answer: String,
    scene: Option<String>,
}

struct Guide {
    line: CoachLine,
    before: usize, // number of completed pairs preceding this coaching event
    at: u64,
}

#[derive(Default)]
pub struct Conversation {
    pairs: Vec<Pair>,
    guide: Option<Guide>,
    pending: Option<(String, Option<String>)>,
    last: u64,
}

impl Conversation {
    pub fn len(&self) -> usize {
        self.pairs.len()
    }
    pub fn label(&self) -> String {
        self.guide
            .as_ref()
            .map(|g| g.line.title.clone())
            .unwrap_or_default()
    }
    pub fn expire(&mut self, t: u64) {
        if self.pending.is_some() {
            return;
        }
        let expired = t.saturating_sub(self.last) >= IDLE_MS;
        if let Some(guide) = &mut self.guide {
            // An unanswered prompt has its own clock. Removing earlier exchanges
            // does not revoke an invitation the player may have only just seen.
            let answered = guide.before < self.pairs.len();
            if (answered && expired) || (!answered && t.saturating_sub(guide.at) >= IDLE_MS) {
                self.guide = None;
            } else if expired {
                guide.before = 0;
                self.last = guide.at;
            }
        }
        if expired {
            self.pairs.clear();
        }
    }
    pub fn coach(&mut self, line: CoachLine, t: u64) {
        self.expire(t);
        self.guide = Some(Guide {
            line,
            before: self.pairs.len() + usize::from(self.pending.is_some()),
            at: t,
        });
        // A passive reminder must never extend the lifetime of old player text.
        if self.pairs.is_empty() {
            self.last = t
        }
    }
    pub fn discard_unanswered(&mut self) {
        if self
            .guide
            .as_ref()
            .is_some_and(|g| g.before >= self.pairs.len())
        {
            self.guide = None;
        }
    }
    pub fn discard_guide(&mut self) {
        self.guide = None;
    }
    pub fn cancel(&mut self) {
        self.pending = None;
        if let Some(guide) = &mut self.guide {
            guide.before = guide.before.min(self.pairs.len());
        }
    }
    pub fn complete(&mut self, answer: &str, t: u64) {
        let Some((question, scene)) = self.pending.take() else {
            return;
        };
        self.pairs.push(Pair {
            question,
            answer: answer.into(),
            scene,
        });
        self.last = t;
        // Bound raw UTF-8 bytes and remove whole pairs, never orphaned fragments.
        while self.pairs.len() > MAX_PAIRS
            || self
                .pairs
                .iter()
                .map(|p| p.question.len() + p.answer.len())
                .sum::<usize>()
                > MAX_PAIR_BYTES
        {
            self.pairs.remove(0);
            if let Some(guide) = &mut self.guide {
                if guide.before == 0 {
                    self.guide = None;
                } else {
                    guide.before -= 1;
                }
            }
        }
    }
    pub fn start(&mut self, input: &str, scene: Option<&str>, t: u64) {
        self.expire(t);
        if [
            "换个话题",
            "换个问题",
            "另一个问题",
            "说点别的",
            "题外话",
            "与上面无关",
            "不聊这个",
            "先不聊",
            "先不说",
        ]
        .iter()
        .any(|s| input.contains(s))
        {
            *self = Self::default();
        }
        self.pending = Some((input.into(), scene.map(str::to_owned)));
    }
    pub fn messages(&self, mut system: String, input: &str) -> Vec<Value> {
        system.push_str("以最新一句为准。若玩家改问新问题，直接答新问题。短答先承接上一问。已说明用途或偏好时，直接结合相关选项回应，不再追问无关的天赋、装备或升华。表达偏好不等于已领取或使用，不推断面板或清单状态。旧地点只作当时背景。");
        if let Some(g) = &self.guide {
            system.push_str(&format!(
                "你先前作为助手给出的提示对应内置攻略「{}」，不代表当前位置。{}",
                g.line.title, g.line.facts
            ));
        }
        for (i, pair) in self.pairs.iter().enumerate() {
            if let Some(area) = &pair.scene {
                system.push_str(&format!("历史第{}轮提问时在「{}」。", i + 1, area));
            }
        }
        let mut messages = vec![json!({"role":"system","content":system})];
        for index in 0..=self.pairs.len() {
            if let Some(guide) = &self.guide
                && guide.before == index
            {
                messages.push(json!({"role":"assistant","content":guide.line.text}));
            }
            if let Some(pair) = self.pairs.get(index) {
                messages.push(json!({"role":"user","content":pair.question}));
                messages.push(json!({"role":"assistant","content":pair.answer}));
            }
        }
        messages.push(json!({"role":"user","content":input}));
        messages
    }
}
