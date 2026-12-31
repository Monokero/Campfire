//! Manual, per-encounter facts only. No image, clipboard content or free-form
//! command can be forwarded through this endpoint.
use crate::{Endpoint, directory};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Enemy {
    Archer,
    Ape,
    Butcher,
    Shield,
    Shaman,
    Ranged,
    Melee,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Squad {
    pub kind: Enemy,
    pub count: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reserve {
    Ezomyte,
    Faridun,
    Lost,
    Gemling,
    Unavailable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allies {
    pub beasts: bool,
    pub humans: bool,
    pub block: bool,
    pub ranged: bool,
    pub other: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Formation {
    /// Viewed from the player's diagram, left-to-right: rear, then front.
    /// None means unchecked. There is deliberately no fallback opponent.
    pub rows: [Option<Squad>; 8],
    pub allies: Allies,
    pub reserve: Option<Reserve>,
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Status,
    Select { revision: u32, map: String },
    Preview { revision: u32, formation: Formation },
    Confirm { revision: u32 },
    Edit { revision: u32 },
    Dismiss { revision: u32 },
    Hints { revision: u32, enabled: bool },
    Hotkey { revision: u32, enabled: bool },
    Finish { revision: u32 },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TacticsRequest {
    pub token: String,
    pub scope: String,
    pub tactics: Operation,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Context {
    #[default]
    Manual,
    Loading,
    Town,
    Field,
    Other,
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub revision: u32,
    pub scene: u32,
    pub context: Context,
    pub detected: String,
    pub map: String,
    pub formation: Formation,
    pub hints: bool,
    pub hotkey: bool,
    pub armed: bool,
    pub combat: bool,
    pub expired: bool,
    pub remaining: Option<u64>,
    pub advice: String,
    pub pin: Option<crate::pins::Visibility>,
}

pub type Response = Result<Status, String>;

pub fn invoke(scope: String, tactics: Operation) -> io::Result<Response> {
    let file = std::fs::File::open(directory().join("endpoint.json"))?;
    let ep: Endpoint = serde_json::from_reader(file.take(512))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_millis(450))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut bytes = serde_json::to_vec(&TacticsRequest {
        token: ep.token,
        scope,
        tactics,
    })?;
    bytes.push(b'\n');
    if bytes.len() > 4096 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    socket.write_all(&bytes)?;
    let mut response = String::new();
    BufReader::new(socket).take(4096).read_line(&mut response)?;
    Ok(serde_json::from_str(&response)?)
}
