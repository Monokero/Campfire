//! BD has its own bounded local route. Never put build codes, notes, clipboard
//! text or the persistent owner identifier in a game action or shared Snapshot.
use crate::{
    Endpoint,
    pins::{header, packet},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::{Duration, Instant},
};

pub const ENDPOINT: &str = "builds-endpoint.json";
pub const OFFLINE: &str = "暂时无法连接 BD 顾问，请检查篝火是否已更新。";
pub const STALE: &str = "角色或话题已切换，请重新打开 BD 顾问。";
pub const INPUT_LIMIT: usize = 512 * 1024;
pub const PACKET_LIMIT: usize = 1152 * 1024;
pub const RESPONSE_LIMIT: usize = 256 * 1024;
pub const VERSION: &str = "0.28.0";
pub const TREE: &str = "1_0";

#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Stage {
    pub phase: String,
    pub level: Option<u8>,
    pub node: String,
    pub condition: String,
    pub attributes: Vec<String>,
    pub upgrade: String,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plan {
    pub id: Option<String>,
    pub title: String,
    pub skill: String,
    pub link: String,
    pub notes: String,
    pub budget: String,
    pub stages: Vec<Stage>,
    /// Count of stages explicitly marked complete by this player.
    pub done: usize,
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Current,
    Target,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    Route,
    Report,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Candidate {
    Paste { slot: String, item: String },
    Other { slot: String },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Status,
    Question {
        kind: QuestionKind,
    },
    Next,
    Save {
        plan: Plan,
    },
    Select {
        id: Option<String>,
    },
    Progress {
        id: String,
        done: usize,
    },
    Delete {
        id: String,
    },
    Level {
        level: Option<u8>,
    },
    Import {
        source: Source,
        text: String,
        remember: bool,
    },
    Discard {
        source: Source,
    },
    Purge,
    Install {
        version: String,
        offline: bool,
    },
    Uninstall,
    Run {
        source: Source,
        candidate: Option<Candidate>,
    },
    Cancel {
        id: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub token: String,
    pub scope: String,
    pub op: Operation,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Equipped {
    pub slot: String,
    pub name: String,
    pub base: String,
    pub replaceable: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub level: u8,
    pub class: String,
    pub ascendancy: String,
    pub tree: String,
    pub passives: usize,
    pub skill: String,
    pub slots: Vec<Equipped>,
    pub restriction: Option<String>,
    pub remembered: bool,
    pub left: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metrics {
    pub life: f64,
    pub available_life: f64,
    pub energy_shield: f64,
    pub armour: Option<f64>,
    pub evasion: Option<f64>,
    pub movement: Option<f64>,
    pub block: Option<f64>,
    pub total_dps: Option<f64>,
    pub combined_dps: Option<f64>,
    pub effective_life: Option<f64>,
    pub physical_hit: Option<f64>,
    pub fire_hit: Option<f64>,
    pub fire_resist: f64,
    pub cold_resist: f64,
    pub lightning_resist: f64,
    pub chaos_resist: f64,
    pub self_hit: Option<f64>,
    pub regen: Option<f64>,
    pub leech: Option<f64>,
    pub speed: Option<f64>,
    pub strength: f64,
    pub dexterity: f64,
    pub intelligence: f64,
    pub req_str: Option<f64>,
    pub req_dex: Option<f64>,
    pub req_int: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Conditions {
    pub version: String,
    pub tree: String,
    pub class: String,
    pub ascendancy: String,
    pub level: u8,
    pub skill: String,
    pub skill_id: String,
    pub boss: String,
    pub monster_level: u8,
    pub weapon_set: u8,
    pub weapon1: String,
    pub weapon2: String,
    pub dual: bool,
    pub oro_limited: bool,
    pub skill_level: Option<u8>,
    pub flames: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub source: Source,
    pub slot: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub conditions: Conditions,
    pub before: Metrics,
    pub after: Option<Metrics>,
    pub warnings: Vec<String>,
    pub elapsed_ms: u64,
    pub peak_bytes: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Progress {
    pub id: String,
    pub task: String,
    pub phase: String,
    pub percent: Option<u8>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub verified: bool,
    pub level: Option<u8>,
    pub manual_level: Option<u8>,
    pub plans: Vec<Plan>,
    pub active: Option<String>,
    pub next: Option<String>,
    pub current: Option<Summary>,
    pub target: Option<Summary>,
    pub installed: bool,
    pub offline_package: bool,
    pub storage_error: bool,
    pub job: Option<Progress>,
    pub report: Option<Report>,
    pub problem: Option<String>,
    /// Returned only by Question. Polls never expose the handoff capability.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    State { state: Box<State> },
    Error { message: String },
}

pub fn exchange(scope: String, op: Operation) -> io::Result<Reply> {
    let ep: Endpoint =
        serde_json::from_reader(File::open(crate::directory().join(ENDPOINT))?.take(512))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_millis(450))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    packet(
        &mut socket,
        &Request {
            token: ep.token,
            scope,
            op,
        },
        PACKET_LIMIT,
    )?;
    header(
        &mut socket,
        Instant::now() + Duration::from_secs(4),
        RESPONSE_LIMIT,
    )
}
