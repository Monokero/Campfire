//! Read-only tail. Reopening each poll respects client rotation and avoids a permanent game-file handle.
#[cfg(windows)]
mod resume;
use super::{Poe2, log::Decoder};
use crate::engine::Engine;
use std::{
    env,
    fs::File,
    hash::{BuildHasher, RandomState},
    io::{self, Read, Seek, SeekFrom},
    path::PathBuf,
    time::SystemTime,
};

const WEGAME_LOG: &str = r"WeGameApps\rail_apps\流放之路：降临(2002052)\logs\Client.txt";

fn default_log() -> PathBuf {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
            System::WindowsProgramming::DRIVE_FIXED,
        };
        // Only test the known relative path at the root of local fixed drives.
        // SAFETY: each root is a zero-terminated UTF-16 drive designator.
        let drives = unsafe { GetLogicalDrives() };
        if let Some(path) = (b'A'..=b'Z')
            .filter(|d| drives & (1 << (d - b'A')) != 0)
            .filter_map(|d| {
                let root = [d as u16, 58, 92, 0];
                (unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED)
                    .then(|| PathBuf::from(format!("{}:\\", char::from(d))).join(WEGAME_LOG))
            })
            .filter(|path| path.is_file())
            .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
        {
            return path;
        }
    }
    PathBuf::from(r"E:\").join(WEGAME_LOG)
}
const BACKFILL: u64 = 512 * 1024;
const LIMIT: usize = 16 * 1024;
const INTERVAL: u64 = 300;

#[cfg(windows)]
fn uptime() -> u64 {
    // SAFETY: this reads Windows uptime only. It takes no pointers or handles.
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}
#[cfg(not(windows))]
fn uptime() -> u64 {
    0
}

#[derive(Default)]
struct Cursor {
    #[cfg(windows)]
    restored_birth: Option<u64>,
    check_login: bool,
    offset: u64,
    created: Option<SystemTime>,
    anchor: u64,
    hash: RandomState,
    partial: Vec<u8>,
    discard: bool,
    historical_line: bool,
    decoder: Decoder,
}
impl Cursor {
    fn anchor(&self, f: &mut File) -> io::Result<u64> {
        let len = self.offset.min(96);
        let mut buf = [0; 96];
        f.seek(SeekFrom::Start(self.offset - len))?;
        f.read_exact(&mut buf[..len as usize])?;
        Ok(self.hash.hash_one(&buf[..len as usize]))
    }
    fn feed(
        &mut self,
        data: &[u8],
        new: bool,
        clock: u64,
        engine: &mut Engine<Poe2>,
        now: u64,
    ) -> bool {
        let mut cancel = false;
        for chunk in data.split_inclusive(|&c| c == b'\n') {
            if self.partial.len() + chunk.len() > LIMIT {
                self.discard = true
            }
            if !self.discard {
                self.partial.extend_from_slice(chunk)
            }
            if !chunk.ends_with(b"\n") {
                self.historical_line |= !new;
                continue;
            }
            if !self.discard
                && let Ok(s) = std::str::from_utf8(&self.partial)
            {
                let now_tick = (new && !self.historical_line).then_some(clock);
                if let Some(evt) = self
                    .decoder
                    .parse(s.trim_end_matches(['\r', '\n']), now_tick)
                {
                    let boundary = matches!(evt.signal, crate::engine::Signal::Session);
                    self.check_login |= boundary;
                    if !new {
                        engine.recap(&evt.signal, evt.at);
                    }
                    cancel |= engine.observe(evt.signal, evt.live || (new && boundary), now);
                }
            } else {
                self.decoder.break_pair();
            }
            self.discard = false;
            self.partial.clear();
            self.historical_line = false;
        }
        cancel
    }
}

pub struct Watcher {
    startup: bool,
    path: PathBuf,
    enabled: bool,
    cursor: Option<Cursor>,
    next: u64,
}

impl Watcher {
    pub fn new() -> Self {
        let custom = env::var_os("CAMPFIRE_POE2_LOG");
        let enabled = custom.as_ref().map_or_else(
            || env::var_os("CAMPFIRE_DATA_DIR").is_none(),
            |p| !p.is_empty() && p != "off",
        );
        Self {
            startup: true,
            path: custom
                .filter(|p| !p.is_empty() && p != "off")
                .map(PathBuf::from)
                .unwrap_or_else(default_log),
            enabled,
            cursor: None,
            next: 0,
        }
    }
    pub fn enable(&mut self, on: bool) {
        if self.enabled != on {
            self.enabled = on;
            self.cursor = None;
            self.next = 0;
        }
    }
    pub fn poll(&mut self, engine: &mut Engine<Poe2>, now: u64, force: bool) -> bool {
        if !force && now < self.next {
            return false;
        }
        self.next = now + INTERVAL;
        let startup = std::mem::take(&mut self.startup);
        if !self.enabled {
            return engine.source("paused", now);
        }
        match self.read(engine, now, startup) {
            Ok(cancel) => cancel,
            Err(e) => {
                self.cursor = None;
                self.next = now + 2500;
                let status = if e.kind() == io::ErrorKind::NotFound {
                    "missing"
                } else {
                    "unavailable"
                };
                engine.source(status, now)
            }
        }
    }
    fn read(&mut self, engine: &mut Engine<Poe2>, now: u64, startup: bool) -> io::Result<bool> {
        let mut file = File::open(&self.path)?;
        let meta = file.metadata()?;
        let len = meta.len();
        let created = meta.created().ok();
        let mut cancel = false;
        if let Some(c) = self.cursor.as_ref()
            && (c.created != created
                || len < c.offset
                || len - c.offset > BACKFILL
                || c.anchor(&mut file)? != c.anchor)
        {
            self.cursor = None;
            cancel |= engine.source("reopening", now);
        }
        let live = self.cursor.is_some();
        let c = self.cursor.get_or_insert_with(|| {
            let offset = len.saturating_sub(BACKFILL);
            Cursor {
                created,
                offset,
                discard: offset > 0,
                ..Default::default()
            }
        });
        #[cfg(windows)]
        if let Some(pid) = engine.recovered_client()
            && resume::alive_since(pid) != c.restored_birth
        {
            engine.revoke_recovery();
        }
        if live && len == c.offset {
            return Ok(cancel);
        }
        file.seek(SeekFrom::Start(c.offset))?;
        let mut data = vec![0; (len - c.offset) as usize];
        file.read_exact(&mut data)?;
        c.offset = len;
        c.anchor = c.anchor(&mut file)?;
        cancel |= engine.source("watching", now);
        #[cfg(windows)]
        if engine.journal.has_login()
            && data.ends_with(b"\n")
            && let Some(guard) = resume::guard(&mut file, len)
        {
            engine.journal.advance_login(len, guard);
        }
        cancel |= c.feed(&data, live, uptime(), engine, now);
        #[cfg(windows)]
        if !live || c.check_login {
            c.check_login = false;
            if let Some(field) = resume::check(&mut file, len, &mut engine.journal, startup) {
                c.restored_birth = Some(field.birth);
                engine.recover_field(field.pid, field.id, field.name, field.level, field.at);
            }
        }
        Ok(cancel)
    }
}

#[cfg(test)]
mod tests;
