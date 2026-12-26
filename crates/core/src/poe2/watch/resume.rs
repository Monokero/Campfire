//! Read-only second pass at startup/login. No history is dispatched as live.
//! A PID alone, last-used profile or most recent level is never sufficient.
use super::{Decoder, File, Read, Seek, SeekFrom, uptime};
use crate::{
    engine::Signal,
    journal::{Journal, Resume},
    poe2::log::{channel, header},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    os::windows::io::AsRawHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME},
    Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle},
    System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
};

const WINDOW: u64 = 4 * 1024 * 1024;
const BUDGET: Duration = Duration::from_millis(200);

/// File identity and a local digest at the exact last committed cursor.
/// No text, account, server or second copy of a character name is persisted.
pub(super) fn guard(file: &mut File, offset: u64) -> Option<[u8; 32]> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: 'file' owns this borrowed handle and 'info' points to a full SDK structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return None;
    }
    let mut buf = [0u8; 256];
    let n = offset.min(buf.len() as u64);
    file.seek(SeekFrom::Start(offset.checked_sub(n)?)).ok()?;
    file.read_exact(&mut buf[..n as usize]).ok()?;
    let mut sha = Sha256::new();
    for word in [
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
        info.ftCreationTime.dwHighDateTime,
        info.ftCreationTime.dwLowDateTime,
    ] {
        sha.update(word.to_le_bytes());
    }
    Some(
        sha.chain_update(offset.to_le_bytes())
            .chain_update(&buf[..n as usize])
            .finalize()
            .into(),
    )
}

fn client(pid: u32, birth: u64) -> [u8; 32] {
    Sha256::new()
        .chain_update(pid.to_le_bytes())
        .chain_update(birth.to_le_bytes())
        .finalize()
        .into()
}

fn process_birth(pid: u32) -> Option<u64> {
    if !crate::overlay::is_game(pid) {
        return None;
    }
    // SAFETY: query only kernel-provided process times. No VM access rights.
    // The handle is closed on both paths and never retained between polls.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut birth = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = GetProcessTimes(handle, &mut birth, &mut exit, &mut kernel, &mut user);
        CloseHandle(handle);
        if ok == 0 || exit.dwHighDateTime != 0 || exit.dwLowDateTime != 0 {
            return None;
        }
        let raw = ((birth.dwHighDateTime as u64) << 32) | birth.dwLowDateTime as u64;
        (raw / 10_000).checked_sub(11_644_473_600_000)
    }
}

fn local_now() -> Option<i64> {
    // SAFETY: GetLocalTime returns the OS local date/time by value.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    local_seconds(
        t.wYear.into(),
        t.wMonth as u8,
        t.wDay as u8,
        t.wHour as u8,
        t.wMinute as u8,
        t.wSecond as u8,
    )
}
fn local_seconds(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<i64> {
    time::Date::from_calendar_date(year, month.try_into().ok()?, day)
        .ok()?
        .with_hms(hour, minute, second)
        .ok()
        .map(|dt| dt.assume_utc().unix_timestamp())
}

fn timestamp(at: &str) -> Option<i64> {
    local_seconds(
        at.get(0..4)?.parse().ok()?,
        at.get(5..7)?.parse().ok()?,
        at.get(8..10)?.parse().ok()?,
        at.get(11..13)?.parse().ok()?,
        at.get(14..16)?.parse().ok()?,
        at.get(17..19)?.parse().ok()?,
    )
}

pub(super) fn check(file: &mut File, len: u64, journal: &mut Journal, startup: bool) -> Option<()> {
    // A saved credential is valid only for the same live client, same file,
    // same committed bytes and an unbroken tail after that position.
    let timer = Instant::now();
    let prior = journal.resume_proof().filter(|old| {
        startup && process_birth(old.pid).is_some_and(|born| old.login == client(old.pid, born))
    });
    let start = if let Some(old) = prior {
        if old.offset > len || len - old.offset > WINDOW || old.guard != guard(file, old.offset)? {
            return None;
        }
        old.offset
    } else {
        len.saturating_sub(WINDOW)
    };
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut data = vec![0; (len - start) as usize];
    file.read_exact(&mut data).ok()?;
    if !data.is_empty() && !data.ends_with(b"\n") {
        return None;
    }
    let mut pos = data.len();
    let mut login = None;
    for raw in data.split_inclusive(|b| *b == b'\n').rev() {
        if timer.elapsed() > BUDGET {
            return None;
        }
        pos -= raw.len();
        if pos == 0 && start > 0 && prior.is_none() {
            break;
        }
        let line = std::str::from_utf8(raw)
            .ok()?
            .trim_end_matches(['\r', '\n']);
        if let Some((pid, tick, _, true)) = header(line) {
            login = Some((pid, tick));
            break;
        }
    }
    let continuous = login.is_none();
    let manual_only = continuous && prior.is_none();
    let (pid, first) = if let Some(login) = login {
        login
    } else if let Some(old) = prior {
        (old.pid, 0)
    } else {
        // When a long active login begins before the scan limit, only
        // the player may establish a checkpoint. Skip the partial first row.
        if !startup || start == 0 {
            return None;
        }
        pos = data.iter().position(|&b| b == b'\n')? + 1;
        let first_line = std::str::from_utf8(&data[pos..]).ok()?.lines().next()?;
        let (pid, tick, _, _) = header(first_line)?;
        (pid, tick)
    };
    let birth = process_birth(pid)?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    let now = uptime();
    let local = local_now()?;
    let born_tick = now.saturating_sub(now_ms.checked_sub(birth)?);
    let block = &data[pos..];
    let mut peers = HashSet::new();
    let mut seen = HashMap::<String, (u8, bool)>::new();
    let mut regressions = HashSet::new();
    let mut decoder = Decoder::default();
    let mut last = first;
    for (i, line) in std::str::from_utf8(block).ok()?.lines().enumerate() {
        let (who, tick, at, _) = header(line)?;
        if timer.elapsed() > BUDGET
            || who != pid
            // A generation could have started before the old cursor.
            || (continuous && channel(line))
            || tick.saturating_add(1000) < born_tick
            || tick.saturating_add(1500) < last
            || tick > now + 1500
            || ((local - timestamp(at)?) * 1000 - now.saturating_sub(tick) as i64).abs() > 5000
        {
            return None;
        }
        last = tick;
        if let Some(event) = decoder.parse(line, None) {
            match event.signal {
                Signal::Session if i != 0 || continuous => return None,
                Signal::Peer(name) => {
                    peers.insert(name);
                }
                Signal::Rank { actor, .. } => {
                    if seen
                        .get(&actor.name)
                        .is_some_and(|(level, _)| *level > actor.level)
                    {
                        regressions.insert(actor.name.clone());
                    }
                    seen.entry(actor.name).or_default().0 = actor.level;
                }
                Signal::Down { name, pair: true } => {
                    seen.entry(name).or_default().1 = true;
                }
                _ => {}
            }
        }
    }
    seen.retain(|name, _| !peers.contains(name));
    let consistent = seen.len() <= 1 && !seen.keys().any(|name| regressions.contains(name));
    let candidate = (seen.len() == 1).then(|| {
        let (name, (level, paired)) = seen.into_iter().next().unwrap();
        (name, level, paired)
    });
    if file.metadata().ok()?.len() != len {
        return None;
    }
    if timer.elapsed() > BUDGET {
        return None;
    }
    let stamp = Resume {
        pid,
        login: client(pid, birth),
        offset: len,
        guard: guard(file, len)?,
        profile: None,
    };
    if manual_only {
        if consistent {
            journal.offer_checkpoint(stamp, peers, candidate.map(|(name, _, _)| name));
        }
    } else {
        journal.login(stamp, startup && consistent, continuous, peers, candidate);
    }
    Some(())
}
