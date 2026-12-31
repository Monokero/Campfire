//! No artwork or clipboard payload in Action/State, CLI, or the endpoint file.
//! A workbench can claim at most three normalized cards in the current scope.
use crate::{Endpoint, directory};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

pub const UNAVAILABLE: &str = "当前不能启动游戏快捷键，请直接粘贴装备或截图。";
pub const STALE: &str = "对话或角色已切换，请重新交付。";
pub const EXPIRED: &str = "没有新的装备，请在游戏里重新复制并按 Alt+Q。";
pub const SNIP_FAILED: &str = "未能打开系统截图。请按 Win+Shift+S 框选后粘贴。";
pub const SNIP: &str = "框选后回到篝火按 Ctrl+V 粘贴，Esc 可取消框选。";

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    Status,
    Shortcut {
        enabled: bool,
    },
    Quick {
        enabled: bool,
    },
    Look,
    ReadItem,
    Claim {
        id: u32,
    },
    Discard {
        id: u32,
    },
    Manual {
        summary: String,
        #[serde(default)]
        rows: Vec<String>,
    },
    Select {
        leases: Vec<u32>,
        rows: Vec<String>,
    },
    Forget,
    Clear,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerceptionRequest {
    pub token: String,
    pub scope: String,
    pub perception: Control,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Item,
    Rejected,
    Snip,
    Unavailable,
}

/// No item name, image, attributes or clipboard metadata in a regular snapshot.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Signal {
    pub id: u32,
    pub source: Source,
}

#[derive(Serialize, Deserialize)]
pub struct Equipment {
    pub category: String,
    pub rarity: String,
    pub names: Vec<String>,
    pub fields: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: u32,
    pub remaining_ms: u64,
    pub item: Equipment,
    pub defaults: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub available: bool,
    pub shortcut: bool,
    pub quick: bool,
    pub signal: Option<Signal>,
    pub lease: Option<u32>,
    pub remaining_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub receipts: Vec<Receipt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn invoke(scope: String, perception: Control) -> io::Result<Status> {
    let ep: Endpoint =
        serde_json::from_reader(std::fs::File::open(directory().join("endpoint.json"))?.take(512))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_millis(450))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut bytes = serde_json::to_vec(&PerceptionRequest {
        token: ep.token,
        scope,
        perception,
    })?;
    bytes.push(b'\n');
    socket.write_all(&bytes)?;
    let mut line = String::new();
    BufReader::new(socket)
        .take(128 * 1024)
        .read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(serde_json::from_str(&line)?)
}
