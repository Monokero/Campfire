//! In-memory chats. No model context or credentials go through these fields.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub revision: u32,
    pub operation: Operation,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    New,
    Open {
        id: u32,
    },
    Find {
        text: String,
    },
    Say {
        text: String,
    },
    // Only hand-entered prompts are eligible for the local action grammar.
    // Pasted text, edited voice drafts and external material use Say instead.
    Typed {
        scope: String,
        text: String,
    },
    Local {
        scope: String,
        action: crate::voice_input::LocalAction,
    },
    Hint,
    More,
    Answer,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct State {
    pub revision: u32,
    pub active: u32,
    pub empty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results: Option<Vec<Hit>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Hit {
    pub id: u32,
    pub title: String,
    pub preview: String,
    pub at: u64,
}
