//! Authenticated, per-topic requests. Never a normal game action or snapshot.
//! A bounded crop follows the short header *after* the local daemon accepts it.
use crate::{Endpoint, directory};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

pub const OFFLINE: &str = "顾问暂不可用，请检查工作台和后台版本。";
pub const STALE: &str = "角色或话题已变，请重新选择。";
pub const MAX_IMAGE: usize = 3 * 1024 * 1024;
pub const BAD_IMAGE: &str = "选区不完整或超过 2.25 MiB，请选小一些。";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Style,
    Skill,
    Ascendancy,
    Weapon,
    Goal,
    Budget,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    Status,
    BuildDraft {
        ticket: String,
    },
    StageCrop {
        until: u64,
    },
    StageRows {
        until: u64,
        rows: String,
    },
    Preview {
        ticket: String,
    },
    ForgetMaterial,
    Preference {
        field: Field,
        value: String,
        persist: bool,
    },
    Search {
        query: String,
    },
    Analyze {
        question: String,
        price: String,
        context: bool,
        material: Option<String>,
        #[serde(default)]
        turns: Vec<String>,
        sources: Vec<String>,
    },
    Confirm {
        id: String,
    },
    OpenSource {
        id: String,
    },
    Cancel,
    Close,
    Clear,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub token: String,
    pub scope: String,
    pub advisor: Op,
    #[serde(default)]
    pub size: usize,
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Facts {
    pub style: String,
    pub goal: String,
    pub budget: String,
    pub skill: String,
    pub ascendancy: String,
    pub weapon: String,
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields, default)]
pub struct Count {
    pub paid: u64,
    pub empty: u64,
    pub failed: u64,
    pub unknown: u64,
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Usage {
    pub total: Count,
    pub week: Count,
    pub today: Count,
    pub warning: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Material {
    pub id: String,
    pub label: String,
    pub until: u64,
    pub image: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Preview {
    pub id: String,
    pub scope_label: String,
    pub text: String,
    pub search: bool,
    pub image: bool,
    pub until: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Source {
    pub id: String,
    pub title: String,
    pub url: String,
    pub domain: String,
    pub excerpt: String,
    pub date: String,
    pub region: String,
    pub patch: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Turn {
    pub id: String,
    pub question: String,
    pub answer: String,
    pub evidence: String,
    pub until: u64,
    pub partial: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub enabled: bool,
    pub stable: bool,
    pub saved: Facts,
    pub facts: Facts,
    pub usage: Usage,
    pub working: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub plan: Option<Preview>,
    pub material: Option<Material>,
    pub turns: Vec<Turn>,
    pub query: String,
    pub searched: String,
    pub sources: Vec<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
}

pub fn invoke(scope: String, advisor: Op, image: Option<String>) -> io::Result<State> {
    let image = image.unwrap_or_default();
    let size = image.len();
    if size > MAX_IMAGE || (size > 0) != matches!(advisor, Op::StageCrop { .. }) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let ep: Endpoint =
        serde_json::from_reader(std::fs::File::open(directory().join("endpoint.json"))?.take(512))?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut socket = TcpStream::connect_timeout(&addr, Duration::from_millis(450))?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut header = serde_json::to_vec(&Request {
        token: ep.token,
        scope,
        advisor,
        size,
    })?;
    if header.len() >= 4096 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    header.push(b'\n');
    socket.write_all(&header)?;
    if size > 0 {
        let mut ack = [0; 1];
        socket.read_exact(&mut ack)?;
        if ack != [1] {
            return Err(io::ErrorKind::InvalidData.into());
        }
        socket.write_all(image.as_bytes())?;
    }
    let mut line = String::new();
    BufReader::new(socket)
        .take((MAX_IMAGE + 384 * 1024) as u64)
        .read_line(&mut line)?;
    if !line.ends_with('\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(serde_json::from_str(&line)?)
}
