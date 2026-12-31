//! Local, bounded conversation switcher. Display entries are never used to
//! reconstruct a model request. Each provider has its own revocable context.
use super::{Action, Adapter, Engine, Entry, Topic};
use crate::deepseek::Conversation;
use campfire_protocol::chat::{Command, Hit, Operation, State};

const MAX_SAVED: usize = 11; // plus the one currently displayed
pub(super) const WELCOME: &str =
    "我在。你先按自己的节奏玩，卡住了就叫我。想试试提醒，可以告诉我「回城提醒我整理仓库」。";

struct Chat {
    id: u32,
    history: Vec<Entry>,
    topic: Topic,
    level: u8,
    focus: String,
    ambiguous: bool,
    dialogue: Conversation,
    local: Vec<Entry>,
}

pub(super) struct Threads {
    pub(super) revision: u32,
    active: u32,
    next: u32,
    saved: Vec<Chat>,
}
impl Default for Threads {
    fn default() -> Self {
        Self {
            // Several workbenches may share one daemon. A queued input from
            // an old window must not be dispatched in a different chat.
            revision: getrandom::u32().unwrap_or(1),
            active: 1,
            next: 2,
            saved: vec![],
        }
    }
}

fn empty(rows: &[Entry]) -> bool {
    rows.is_empty() || matches!(rows, [line] if line.kind=="coach" && line.text == WELCOME)
}

fn hit(id: u32, rows: &[Entry], q: &str) -> Option<Hit> {
    let rows = match rows {
        [first, rest @ ..] if first.kind == "coach" && first.text == WELCOME => rest,
        other => other,
    };
    let last = rows.last()?;
    let first = rows
        .iter()
        .find(|row| row.kind == "user")
        .unwrap_or(&rows[0]);
    let (source, start) = if q.is_empty() {
        (last, 0)
    } else {
        rows.iter().rev().find_map(|row| {
            let text = row.text.to_lowercase();
            let index = text.find(q)?;
            Some((row, text[..index].chars().count().saturating_sub(12)))
        })?
    };
    let preview: String = source.text.chars().skip(start).take(86).collect();
    Some(Hit {
        id,
        title: first.text.chars().take(48).collect(),
        preview: if start == 0 {
            preview
        } else {
            format!("…{preview}")
        },
        at: last.at,
    })
}

impl Threads {
    pub(super) fn clear_providers(&mut self) {
        for chat in &mut self.saved {
            chat.dialogue = Conversation::default();
            chat.local.clear();
        }
    }

    pub(super) fn expire(&mut self, t: u64) {
        for chat in &mut self.saved {
            chat.dialogue.expire(t);
        }
    }

    pub(super) fn discard_unanswered(&mut self) {
        for chat in &mut self.saved {
            chat.dialogue.discard_unanswered();
        }
    }
}

impl<A: Adapter> Engine<A> {
    pub(super) fn chat_state(&self, search: Option<String>) -> State {
        State {
            feedback: None,
            local_command: None,
            revision: self.threads.revision,
            active: self.threads.active,
            empty: empty(&self.history),
            results: search.map(|text| {
                let q = text
                    .trim()
                    .chars()
                    .take(120)
                    .collect::<String>()
                    .to_lowercase();
                hit(self.threads.active, &self.history, &q)
                    .into_iter()
                    .chain(
                        self.threads
                            .saved
                            .iter()
                            .rev()
                            .filter_map(|chat| hit(chat.id, &chat.history, &q)),
                    )
                    .collect()
            }),
        }
    }

    // Search is read-only. Neither searching nor opening the current chat
    // cancels speech or a pending model answer.
    pub(super) fn chat_action(&mut self, cmd: Command, t: u64) -> (Action, Option<String>) {
        if self.threads.revision != cmd.revision {
            return (Action::State, None);
        }
        let target = match cmd.operation {
            Operation::Say { text } => return (Action::Say(text), None),
            // The daemon must have routed these already. Never let a local
            // operation fall back to a model if there is no desktop router.
            Operation::Typed { .. }
            | Operation::Local { .. }
            | Operation::Review { .. }
            | Operation::External { .. } => return (Action::State, None),
            Operation::Hint => return (Action::Hint, None),
            Operation::More => return (Action::More, None),
            Operation::Answer => return (Action::Answer, None),
            Operation::Find { text } => return (Action::State, Some(text)),
            Operation::New if !empty(&self.history) => None,
            Operation::New => return (Action::State, None),
            Operation::Open { id } => {
                let Some(index) = self.threads.saved.iter().position(|chat| chat.id == id) else {
                    return (Action::State, None);
                };
                Some(self.threads.saved.remove(index))
            }
        };
        self.speech = None;
        self.pending = None;
        self.cloud.cancel_chat();
        if self.ollama_history.last().is_some_and(|e| e.kind == "user") {
            self.ollama_history.pop();
        }
        let old = Chat {
            id: self.threads.active,
            history: std::mem::take(&mut self.history),
            topic: self.topic,
            level: self.level,
            focus: std::mem::take(&mut self.journal.focus),
            ambiguous: std::mem::take(&mut self.journal.ambiguous),
            dialogue: std::mem::take(&mut self.cloud.dialogue),
            local: std::mem::take(&mut self.ollama_history),
        };
        if !empty(&old.history) {
            if self.threads.saved.len() == MAX_SAVED {
                self.threads.saved.remove(0);
            }
            self.threads.saved.push(old);
        }
        self.threads.revision = self.threads.revision.wrapping_add(1);
        if let Some(chat) = target {
            self.threads.active = chat.id;
            self.history = chat.history;
            self.topic = chat.topic;
            self.level = chat.level;
            self.journal.focus = chat.focus;
            self.journal.ambiguous = chat.ambiguous;
            self.cloud.dialogue = chat.dialogue;
            self.cloud.dialogue.expire(t);
            self.ollama_history = chat.local;
        } else {
            self.threads.active = self.threads.next;
            self.threads.next = self.threads.next.wrapping_add(1);
            self.topic = Topic::Reward;
            self.level = 0;
            self.welcome();
        }
        (Action::State, None)
    }
}
