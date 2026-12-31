//! Opt-in, loopback-only pin IPC. The ordinary snapshot, action stream and
//! diagnostics do not carry pin text or image data. RGBA follows the bounded
//! header only after the daemon has accepted a scoped upload.
use crate::Endpoint;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::Path,
    time::{Duration, Instant},
};

pub const FILE: &str = "pins-endpoint.json";
pub const OFFLINE: &str = "贴屏暂不可用，请确认工作台与后台版本一致。";
pub const STALE: &str = "已换档或开启新对话，请重新选择内容。";
pub const BAD_IMAGE: &str = "图片无效或太大，请缩小后再试。";
pub const HEADER_LIMIT: usize = 12 * 1024;
pub const REPLY_LIMIT: usize = 96 * 1024;

#[derive(Clone, Copy, Eq, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Last,
    All,
}

/// Percent positions are relative to the space available on the selected
/// display, never absolute virtual-desktop coordinates.
#[derive(Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub side: Side,
    /// Omitted by clients that already supply an explicit screen position.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<u8>,
    pub y: u8,
    pub scale: u8,
    pub opacity: u8,
    pub desktop: bool,
    pub minutes: u8,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            side: Side::Right,
            x: None,
            y: Self::GAME_Y,
            automatic: true,
            scale: 100,
            opacity: 84,
            desktop: false,
            minutes: 15,
        }
    }
}

impl Style {
    pub const GAME_Y: u8 = 40;

    pub fn auto_game(self) -> bool {
        self.automatic && !self.desktop && self.x.is_none() && self.y == Self::GAME_Y
    }

    pub fn valid(self) -> bool {
        self.x.is_none_or(|x| x <= 100)
            && self.y <= 100
            && (70..=160).contains(&self.scale)
            && (35..=100).contains(&self.opacity)
            && matches!(self.minutes, 0 | 1 | 5 | 15 | 60)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Payload {
    Text { text: String },
    Image { image: String },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    List,
    Show { payload: Payload, style: Style },
    Edit { id: u32, style: Style },
    Toggle { id: u32, hidden: bool },
    Delete { id: u32 },
    Close { target: Target },
    Stage { width: u32, height: u32 },
    Preview { id: u32 },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub token: String,
    pub scope: String,
    pub op: Operation,
    /// Center of the caller's own workbench window, obtained natively.
    pub anchor: Option<[i32; 2]>,
}

#[derive(Clone, Copy, Eq, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Hidden,
    Waiting,
    Visible,
    Crowded,
    Failed,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: u32,
    pub style: Style,
    pub text: Option<String>,
    pub remaining: Option<u64>,
    pub visibility: Visibility,
    pub shortened: bool,
}

#[derive(Serialize, Deserialize)]
pub struct PinState {
    pub items: Vec<Item>,
}

/// Preview is the only reply with a binary body. Width and height occupy the
/// first eight bytes of the Tauri raw reply, followed by tightly packed RGBA.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    State { state: PinState },
    Staged { image: String },
    Preview { width: u32, height: u32 },
    Error { message: String },
}

pub fn valid_scope(scope: &str) -> bool {
    !scope.is_empty()
        && scope.len() <= 100
        && scope
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-.".contains(&b))
}

pub fn rgba_len(width: u32, height: u32) -> Option<usize> {
    if (1..=1600).contains(&width) && (1..=1600).contains(&height) && width * height <= 1_440_000 {
        Some((width * height * 4) as usize)
    } else {
        None
    }
}

pub fn packet(stream: &mut TcpStream, value: &impl Serialize, limit: usize) -> io::Result<()> {
    let raw = serde_json::to_vec(value)?;
    if raw.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    stream.write_all(&(raw.len() as u32).to_le_bytes())?;
    stream.write_all(&raw)
}

/// Per-call OS timeouts alone would let a trickling peer block unrelated pins.
pub fn read_exact(stream: &mut TcpStream, mut dst: &mut [u8], until: Instant) -> io::Result<()> {
    while !dst.is_empty() {
        let timeout = until.saturating_duration_since(Instant::now());
        if timeout.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(timeout))?;
        let n = stream.read(dst)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        dst = &mut dst[n..];
    }
    Ok(())
}

pub fn header<T: serde::de::DeserializeOwned>(
    stream: &mut TcpStream,
    until: Instant,
    limit: usize,
) -> io::Result<T> {
    let mut prefix = [0; 4];
    read_exact(stream, &mut prefix, until)?;
    let n = u32::from_le_bytes(prefix) as usize;
    if !(1..=limit).contains(&n) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; n];
    read_exact(stream, &mut bytes, until)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn exchange(
    dir: &Path,
    scope: String,
    op: Operation,
    anchor: Option<[i32; 2]>,
    rgba: &[u8],
) -> io::Result<(Reply, Vec<u8>)> {
    let ep: Endpoint = serde_json::from_reader(fs::File::open(dir.join(FILE))?.take(512))?;
    let endpoint = SocketAddr::from((Ipv4Addr::LOCALHOST, ep.port));
    let mut stream = TcpStream::connect_timeout(&endpoint, Duration::from_millis(450))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    stream.set_nodelay(true)?;
    let request = Request {
        token: ep.token,
        scope,
        op,
        anchor,
    };
    packet(&mut stream, &request, HEADER_LIMIT)?;
    let until = Instant::now() + Duration::from_secs(2);
    if !rgba.is_empty() {
        let mut ready = [0u8];
        read_exact(&mut stream, &mut ready, until)?;
        if ready == [0] {
            return Ok((
                Reply::Error {
                    message: STALE.into(),
                },
                Vec::new(),
            ));
        }
        if ready != [1] {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        stream.write_all(rgba)?;
    }
    let reply: Reply = header(&mut stream, until, REPLY_LIMIT)?;
    let mut body = Vec::new();
    if let Reply::Preview { width, height } = reply {
        if width > 320 || height > 320 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let count = rgba_len(width, height).ok_or(io::ErrorKind::InvalidData)?;
        body.reserve(8 + count);
        body.extend(width.to_le_bytes());
        body.extend(height.to_le_bytes());
        body.resize(count + 8, 0);
        read_exact(&mut stream, &mut body[8..], until)?;
    }
    Ok((reply, body))
}
