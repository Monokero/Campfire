//! Ephemeral voice state travels on an authenticated request, never in a game snapshot.
use crate::{Endpoint, directory};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Wake {
    #[default]
    Campfire,
    Pine,
}
impl Wake {
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Campfire => "篝火",
            Self::Pine => "你好小松",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    Status,
    Start { wake: Wake, commands: bool },
    Stop,
    Install,
    CancelInstall,
    Review,
    Revise { id: u64, text: String },
    Discard { id: u64 },
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceRequest {
    pub token: String,
    pub scope: String,
    pub voice: Control,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Default, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Off,
    Installing,
    Loading,
    Paused,
    Waiting,
    Listening,
    Decoding,
    Ready,
    Error,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Last,
    All,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LocalAction {
    MapTodo {},
    ReadItem {},
    BuildNext {},
    BuildAttributes {},
    Pin {
        #[serde(skip_serializing_if = "Option::is_none")]
        side: Option<Side>,
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<u8>,
    },
    HidePins {
        target: Target,
    },
    Memo {
        text: String,
    },
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallStage {
    Connecting,
    Downloading,
    Retry,
    Verifying,
    Extracting,
    Installing,
    Cancelling,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallPart {
    Runtime,
    Model,
    Pack,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub stage: InstallStage,
    pub part: InstallPart,
    pub attempt: u8,
    pub bytes: u64,
    pub total: u64,
    pub percent: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bps: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_seconds: Option<u64>,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<InstallProgress>,
    #[serde(default)]
    pub install_failed: bool,
    pub enabled: bool,
    pub installed: bool,
    pub commands: bool,
    pub wake: Wake,
    pub phase: Phase,
    pub hint: String,
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intent: Option<LocalAction>,
}

pub fn invoke(scope: String, voice: Control) -> io::Result<Status> {
    let ep: Endpoint = serde_json::from_slice(&std::fs::read(directory().join("endpoint.json"))?)?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_millis(450))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut bytes = serde_json::to_vec(&VoiceRequest {
        token: ep.token,
        scope,
        voice,
    })?;
    bytes.push(b'\n');
    socket.write_all(&bytes)?;
    let mut response = String::new();
    BufReader::new(socket).take(8192).read_line(&mut response)?;
    Ok(serde_json::from_str(&response)?)
}
