//! Local IPC. Only the desktop shell reads the endpoint file. No browser HTTP API.
pub mod advisor;
pub mod builds;
pub mod chat;
pub mod credential;
#[cfg(windows)]
pub mod desktop;
pub mod model;
pub mod perception;
pub mod pins;
pub mod pricing;
pub mod tactics;
pub mod voice_input;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    time::Duration,
};

pub fn directory() -> PathBuf {
    if let Some(dir) = std::env::var_os("CAMPFIRE_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .expect("Set CAMPFIRE_DATA_DIR to a private directory");
    PathBuf::from(base).join("Campfire").join("v1")
}

#[derive(Serialize, Deserialize)]
pub struct Endpoint {
    pub port: u16,
    pub token: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    State,
    Chat(chat::Command),
    Overlay(bool),
    OverlayDemo(bool),
    OverlayPriority(String),
    CheckUpdate,
    InstallUpdate(String),
    Explore,
    Town,
    Loading,
    Death,
    Pending,
    Collected,
    Skip,
    Unsure,
    Hint,
    More,
    Answer,
    Quiet,
    Resume,
    Mute,
    Unmute,
    Voice(bool),
    Watch(bool),
    Mark(String),
    Clue(String),
    Profile(String),
    DeleteProfile(String),
    AllowProfileCreation(String),
    BindProfile(String),
    AutoSwitch(bool),
    AutoCheck(bool),
    Model(String),
    ModelAuto(String),
    ModelStartup(model::Startup),
    Deepseek(credential::Change),
    ClearContext,
    Reset,
    Stop,
    Say(String),
    Note(String),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub token: String,
    pub action: Action,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    pub at: u64,
    pub kind: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PastEvent {
    pub at: String,
    pub label: String,
}

/// Public, filtered evidence only. Never include raw log lines, actor names or server details.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Sensing {
    pub status: String,
    pub area: String,
    pub area_level: u8,
    pub area_at: String,
    pub last_level: String,
    pub historical: bool,
    /// A verified pre-start location, usable strictly for the local checklist.
    #[serde(default)]
    pub restored: bool,
    pub loading: bool,
    pub manual: bool,
    pub events: u64,
    pub recent: Vec<PastEvent>,
}

/// Only the profile picker and local progress file carry character names.
/// Never feed them into Sensing, event history or model prompts.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Eq)]
pub struct Character {
    pub name: String,
    pub class: String,
    pub level: u8,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    pub id: u16,
    #[serde(default)]
    pub marks: usize,
    #[serde(flatten)]
    pub character: Character,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Campaign {
    pub profile: u16,
    pub profiles: Vec<Profile>,
    pub candidates: Vec<Character>,
    pub auto_switch: bool,
    pub identity: String,
    pub identity_source: String,
    pub can_delete: bool,
    pub delete_error: bool,
    pub tools_ready: bool,
    pub cleanup_pending: bool,
    pub explicit_creation: bool,
    pub revision: u32,
    pub locked: bool,
    pub auto_check: bool,
    pub save_error: bool,
    pub marks: std::collections::BTreeMap<String, String>,
    pub visited: Vec<String>,
    pub area: String,
    pub focus: String,
    pub next: String,
}

/// Only the three optional groups can be hidden. Permanent rewards stay on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayPriorities {
    pub recommended: bool,
    pub optional: bool,
    pub exploration: bool,
}

impl Default for OverlayPriorities {
    fn default() -> Self {
        Self {
            recommended: true,
            optional: false,
            exploration: false,
        }
    }
}

/// Desktop controls expose only a summary. Click tokens stay inside the daemon.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OverlayInfo {
    pub enabled: bool,
    pub reason: String,
    pub pending: usize,
    #[serde(default)]
    pub filtered: usize,
    // A pre-filter daemon has no such field. Preserve that distinction across
    // the Tauri bridge so the workbench can disable unsupported commands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priorities: Option<OverlayPriorities>,
    pub demo: String,
    pub save_error: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(default)]
    pub chat: Option<chat::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perception: Option<perception::Signal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tactics_open: Option<u32>,
    // Clients attached to an older, still-running daemon can suggest restarting
    // that daemon without ever sending it a command it does not understand.
    #[serde(default)]
    pub overlay: Option<OverlayInfo>,
    #[serde(default)]
    pub update: String,
    #[serde(default)]
    pub campaign: Campaign,
    #[serde(default)]
    pub sensing: Sensing,
    pub session: u32,
    pub game: String,
    pub elapsed: u64,
    pub location: String,
    pub reward: String,
    pub note: String,
    pub deaths: usize,
    pub quiet_left: u64,
    pub muted: bool,
    pub voice: bool,
    pub model: String,
    #[serde(default)]
    pub deepseek: Option<credential::Info>,
    #[serde(default)]
    pub model_settings: Option<model::Settings>,
    #[serde(default)]
    pub usage: Option<model::Report>,
    pub thinking: bool,
    pub waiting: Option<u64>,
    pub reason: String,
    pub decision: String,
    pub history: Vec<Entry>,
    pub trace: Vec<Entry>,
    pub topic: String,
    pub level: u8,
}

pub fn invoke(action: Action) -> io::Result<Snapshot> {
    let raw = fs::read(directory().join("endpoint.json"))?;
    let ep: Endpoint = serde_json::from_slice(&raw)?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_millis(450))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = serde_json::to_vec(&Request {
        token: ep.token,
        action,
    })?;
    line.push(b'\n');
    socket.write_all(&line)?;
    let mut response = String::new();
    BufReader::new(socket)
        .take(512 * 1024)
        .read_line(&mut response)?;
    Ok(serde_json::from_str(&response)?)
}
