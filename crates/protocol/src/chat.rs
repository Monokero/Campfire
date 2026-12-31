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
    // A read-only classification before offering the advisor's search UI.
    Review {
        scope: String,
        text: String,
    },
    // Keep the untrusted origin of pasted and dictated text even when edited.
    External {
        scope: String,
        text: String,
    },
    // Only hand-entered prompts are eligible for the local action grammar.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_command: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Hit {
    pub id: u32,
    pub title: String,
    pub preview: String,
    pub at: u64,
}
