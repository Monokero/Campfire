//! Private one-way pipe from the foreground shortcut to the price popup.
//! Item text never goes through Action/State, storage, or conversation history.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(tag = "status", content = "text", rename_all = "snake_case")]
pub enum PriceUpdate {
    Waiting,
    Item(String),
    Expired,
    Retry,
    Manual,
    Hide,
    Resume,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    Normal,
    Shift,
    Off,
}

impl Shortcut {
    pub fn load() -> Self {
        match std::fs::read(crate::directory().join("price-key.json")) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::Normal,
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(Self::Off),
            _ => Self::Off,
        }
    }
    pub fn save(self) -> std::io::Result<()> {
        std::fs::write(
            crate::directory().join("price-key.json"),
            serde_json::to_vec(&self)?,
        )
    }
}
