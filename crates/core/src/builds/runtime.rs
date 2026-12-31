//! Optional community engine. Consent is version-specific. Only an exact,
//! SHA-256 pinned release can be unpacked. Never run its updater / EXE or
//! extract arbitrary archive paths. Source licenses remain alongside the DLLs.
use super::{Result, Task, process};
use flate2::read::DeflateDecoder;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ};

const DIRECTORY: &str = "bd-pob2-0.28.0";
const STAGE: &str = ".bd-pob2-preparing";
const OFFLINE: &str = "bd-offline";
const IO: &str = "计算器文件不可用。请检查剩余空间与目录权限。";
pub const INVALID: &str = "PoB2 文件不完整或 SHA-256 不匹配，已拒绝加载。请移除计算器后重新安装。";
const NETWORK: &str = "未能下载社区版 PoB2。请检查网络或使用同版本离线文件。";
const ARCHIVE: u64 = 495745946;
const PACK: usize = 40628121;
const ASSETS: usize = 1289;
const PACK_FILE: &str = "scripts.dat";

struct FileSpec {
    name: &'static str,
    size: u64,
    digest: &'static str,
}
struct Source {
    spec: FileSpec,
    url: &'static str,
}

const SOURCES: [Source; 3] = [
    Source {
        spec: FileSpec {
            name: "portable.zip",
            size: ARCHIVE,
            digest: "c16c5187a75c4ebab14875ec69bd3e67941423b14cc9077f838d424d90a71d60",
        },
        url: "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/releases/download/v0.28.0/PathOfBuildingCommunity-PoE2-Portable.zip",
    },
    Source {
        spec: FileSpec {
            name: "HeadlessWrapper.lua",
            size: 2494,
            digest: "c23402983ee99e683108f3da7182a67837fd76bf3594ae5cb91906ce691e16ad",
        },
        url: "https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/e149e23ace8f0af29a50b385d0703c28b3b74701/src/HeadlessWrapper.lua",
    },
    Source {
        spec: FileSpec {
            name: "_SimpleGraphic.def.lua",
            size: 13495,
            digest: "2466cf30b4ebd7633a499374aacba812dc8093c679c6158e47fa8e023e5957fe",
        },
        url: "https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/e149e23ace8f0af29a50b385d0703c28b3b74701/src/_SimpleGraphic.def.lua",
    },
];

const FILES: [FileSpec; 5] = [
    FileSpec {
        name: "vcruntime140.dll",
        size: 178616,
        digest: "d1f4225df2cd877dbf130d5668a021dce3f94118455ff5ec952061c30afc9ce7",
    },
    FileSpec {
        name: "lua51.dll",
        size: 642048,
        digest: "b11ad41b03d7aabe379fc38c1a490cfc53d7ab7d4d99c5bfadbbb27c09883e29",
    },
    FileSpec {
        name: "lua-utf8.dll",
        size: 176128,
        digest: "5f731810915f3ee060ea9de81d128da59130c5b48f2924dbb311ac66607319a3",
    },
    FileSpec {
        name: "LICENSE.md",
        size: 67979,
        digest: "22d2d075c1d361971764fbbd1e12e1485bdf35f0769ffac4eca8a79afc60dda8",
    },
    FileSpec {
        name: PACK_FILE,
        size: PACK as u64,
        digest: "26f395a2b421dd4238550222cb432dd71d98d8511bd44a2bc3347529586068b5",
    },
];

fn check_dir(path: &Path) -> Result<()> {
    let m = path.symlink_metadata().map_err(|_| IO)?;
    if !path.is_absolute() || !m.is_dir() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(INVALID);
    }
    Ok(())
}

fn read_locked(dir: &Path, spec: &FileSpec, task: Option<&Task>) -> Result<File> {
    let path = dir.join(spec.name);
    let meta = path.symlink_metadata().map_err(|_| INVALID)?;
    if !meta.is_file()
        || meta.len() != spec.size
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(INVALID);
    }
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|_| INVALID)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        if let Some(task) = task {
            task.check()?;
        }
        let n = file.read(&mut buf).map_err(|_| INVALID)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if super::hex(&hash.finalize()) != spec.digest {
        return Err(INVALID);
    }
    file.rewind().map_err(|_| INVALID)?;
    Ok(file)
}

fn put(dir: &Path, spec: &FileSpec, bytes: &[u8]) -> Result<()> {
    if bytes.len() as u64 != spec.size || super::hex(&Sha256::digest(bytes)) != spec.digest {
        return Err(INVALID);
    }
    let mut f = File::create_new(dir.join(spec.name)).map_err(|_| IO)?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|_| IO)
}

// Early TLS and redirect latency can dwarf the first few chunks. Until
// there's a useful sample, show progress without a false ETA.
fn download_eta(bytes: u64, elapsed: u64) -> Option<u64> {
    if !(16 * 1024 * 1024..ARCHIVE).contains(&bytes) || !(4..610).contains(&elapsed) {
        return None;
    }
    let seconds = ((ARCHIVE - bytes) * elapsed).div_ceil(bytes);
    (seconds + elapsed < 610).then_some(seconds)
}

fn download(dir: &Path, source: &Source, task: &Task) -> Result<()> {
    let dest = dir.join(source.spec.name);
    if dest.try_exists().map_err(|_| IO)? {
        return Err(IO);
    }
    let mut command = process::command(&process::system_dir()?.join("curl.exe"))?;
    // Honor the user's HTTPS routing without exposing the environment to the
    // engine. Do not attempt a second, direct connection around a failed proxy.
    for name in ["HTTPS_PROXY", "NO_PROXY"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    // -q must come first to disable all per-user curl config. No PATH lookup,
    // credentials, cookies, client data, arbitrary host or request headers.
    command
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "20",
            "--retry",
            "2",
            "--retry-delay",
            "2",
            "--retry-all-errors",
            "--max-time",
            if source.spec.size == ARCHIVE {
                "600"
            } else {
                "45"
            },
            "--max-filesize",
        ])
        .arg(source.spec.size.to_string())
        .arg("--output")
        .arg(&dest)
        .arg(source.url);
    let mut helper = process::Isolated::start(command, 256 * 1024 * 1024)?;
    let started = std::time::Instant::now();
    let ok = helper.wait(task, 610, || {
        if source.spec.size != ARCHIVE {
            task.update("下载无界面入口", Some(0));
            return;
        }
        let n = dest
            .metadata()
            .map(|m| m.len())
            .unwrap_or_default()
            .min(ARCHIVE);
        let percent = (75 * n / ARCHIVE) as u8;
        let elapsed = started.elapsed().as_secs();
        if let Some(seconds) = download_eta(n, elapsed) {
            task.update(&format!("下载中 · 约余 {seconds} 秒"), Some(percent));
        } else {
            task.update("下载固定版本", Some(percent))
        }
    })?;
    if ok {
        return Ok(());
    }
    let code = helper.process.wait().ok().and_then(|status| status.code());
    Err(match code {
        Some(22) => "GitHub 暂时无法提供指定版本。可重试或改用离线文件。",
        Some(23) => "保存下载文件失败，请检查磁盘空间和目录权限。",
        Some(28) => "连接 GitHub 超时。可重试或改用同版本离线文件。",
        Some(60) => "GitHub 证书校验未通过，已停止下载。",
        Some(63) => "下载文件超出指定大小，已停止安装。",
        _ => NETWORK,
    })
}

fn bytes_at<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N]> {
    data.get(offset..)
        .and_then(|s| s.get(..N))
        .and_then(|s| s.try_into().ok())
        .ok_or(INVALID)
}
fn word(data: &[u8], offset: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(bytes_at(data, offset)?) as usize)
}
fn dword(data: &[u8], offset: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(bytes_at(data, offset)?) as usize)
}

fn read_at(file: &mut File, offset: u64, len: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0; len];
    file.seek(SeekFrom::Start(offset))
        .and_then(|_| file.read_exact(&mut bytes))
        .map_err(|_| INVALID)?;
    Ok(bytes)
}

fn script(name: &str) -> bool {
    (name == "manifest.xml" || name.ends_with(".lua"))
        && !name.starts_with("TreeData/0_")
        && !matches!(
            name,
            "LaunchServer.lua" | "UpdateCheck.lua" | "UpdateApply.lua"
        )
}

// Only this immutable archive layout is recognized. All selected entries are
// method 8, ZIP32. Entry names are in-memory Lua keys, never filesystem paths.
fn unpack(
    zip: &mut File,
    dir: &Path,
    task: &Task,
    assets: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let eocd = read_at(zip, ARCHIVE - 22, 22)?;
    if !eocd.starts_with(b"PK\x05\x06") || word(&eocd, 10)? != 2142 || dword(&eocd, 12)? != 220944 {
        return Err(INVALID);
    }
    let cd = read_at(zip, dword(&eocd, 16)? as u64, 220944)?;
    let mut offset = 0;
    let mut total = 0;
    for _ in 0..2142 {
        task.check()?;
        let row = cd.get(offset..).ok_or(INVALID)?;
        if !row.starts_with(b"PK\x01\x02") {
            return Err(INVALID);
        }
        let n = word(row, 28)?;
        let name = std::str::from_utf8(row.get(46..46 + n).ok_or(INVALID)?).map_err(|_| INVALID)?;
        offset += 46 + n + word(row, 30)? + word(row, 32)?;
        let fixed = FILES[..4].iter().find(|s| s.name == name);
        if !script(name) && fixed.is_none() {
            continue;
        }
        let (packed, raw) = (dword(row, 20)?, dword(row, 24)?);
        if word(row, 10)? != 8
            || raw > 16 * 1024 * 1024
            || packed > 16 * 1024 * 1024
            || name.len() > 512
            || !name.is_ascii()
        {
            return Err(INVALID);
        }
        total += raw;
        if total > 48 * 1024 * 1024 {
            return Err(INVALID);
        }
        let local = dword(row, 42)? as u64;
        let head = read_at(zip, local, 30)?;
        if !head.starts_with(b"PK\x03\x04") || word(&head, 26)? != n {
            return Err(INVALID);
        }
        let start = local + 30 + n as u64 + word(&head, 28)? as u64;
        zip.seek(SeekFrom::Start(start)).map_err(|_| INVALID)?;
        let mut out = Vec::with_capacity(raw);
        DeflateDecoder::new((&mut *zip).take(packed as u64))
            .take(raw as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| INVALID)?;
        if out.len() != raw {
            return Err(INVALID);
        }
        if let Some(spec) = fixed {
            put(dir, spec, &out)?;
        } else if assets.insert(name.into(), out).is_some() {
            return Err(INVALID);
        }
    }
    if offset != cd.len() {
        return Err(INVALID);
    }
    Ok(())
}

fn prepare(dir: &Path, stage: &Path, task: &Task, local: bool) -> Result<()> {
    let offline = dir.join(OFFLINE);
    if offline.try_exists().map_err(|_| IO)? != local {
        return Err("安装来源已变化，请重新确认。");
    }
    let source = if local {
        check_dir(&offline)?;
        &offline
    } else {
        stage
    };
    if !local {
        // Fail fast on access to raw.githubusercontent.com before the large ZIP.
        for item in [&SOURCES[1], &SOURCES[2], &SOURCES[0]] {
            task.check()?;
            download(stage, item, task)?;
        }
    }
    task.update("核验下载文件", Some(78));
    {
        let mut archive = read_locked(source, &SOURCES[0].spec, Some(task))?;
        let mut assets = BTreeMap::new();
        for item in &SOURCES[1..] {
            let mut bytes = Vec::new();
            read_locked(source, &item.spec, Some(task))?
                .read_to_end(&mut bytes)
                .map_err(|_| INVALID)?;
            assets.insert(item.spec.name.into(), bytes);
        }
        task.update("提取计算模块", Some(88));
        unpack(&mut archive, stage, task, &mut assets)?;
        if assets.len() != ASSETS {
            return Err(INVALID);
        }
        let mut bytes = Vec::with_capacity(PACK);
        for (key, value) in assets {
            bytes.extend_from_slice(&(key.len() as u16).to_le_bytes());
            bytes.extend_from_slice(&(value.len() as u32).to_le_bytes());
            bytes.extend_from_slice(key.as_bytes());
            bytes.extend_from_slice(&value);
        }
        task.update("核对离线模块", Some(96));
        task.check()?;
        put(stage, &FILES[4], &bytes)?;
    }
    if !local {
        for source in &SOURCES {
            fs::remove_file(stage.join(source.spec.name)).map_err(|_| IO)?;
        }
    }
    for spec in &FILES {
        read_locked(stage, spec, Some(task))?;
    }
    task.check()
}

fn clean(dir: &Path, preparing: bool) -> Result<()> {
    if !dir.try_exists().map_err(|_| IO)? {
        return Ok(());
    }
    check_dir(dir)?;
    for spec in FILES
        .iter()
        .chain(SOURCES.iter().filter(|_| preparing).map(|s| &s.spec))
    {
        let file = dir.join(spec.name);
        if let Err(e) = fs::remove_file(file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(IO);
        }
    }
    // Never recurse through user-writable folders or delete unknown files.
    fs::remove_dir(dir).map_err(|_| IO)
}

pub fn installed(dir: &Path) -> bool {
    dir.join(DIRECTORY).exists()
}

pub fn uninstall(dir: &Path) -> Result<()> {
    check_dir(dir)?;
    clean(&dir.join(STAGE), true)?;
    clean(&dir.join(DIRECTORY), false)
}

pub fn offline(dir: &Path) -> bool {
    dir.join(OFFLINE).exists()
}

pub fn install(dir: &Path, task: &Task, local: bool) -> Result<()> {
    check_dir(dir)?;
    if installed(dir) {
        return Err("已有计算器文件，请先移除再安装。");
    }
    let stage = dir.join(STAGE);
    clean(&stage, true)?;
    fs::create_dir(&stage).map_err(|_| IO)?;
    let result = prepare(dir, &stage, task, local).and_then(|()| {
        task.check()?;
        fs::rename(&stage, dir.join(DIRECTORY)).map_err(|_| IO)
    });
    if result.is_err() {
        let _ = clean(&stage, true);
    }
    result
}

pub struct Runtime {
    pub dir: PathBuf,
    pub assets: Vec<(String, Vec<u8>)>,
    _locks: Vec<File>,
}

pub fn verified(dir: &Path) -> Result<Runtime> {
    check_dir(dir)?;
    let root = dir.join(DIRECTORY);
    check_dir(&root)?;
    let mut locks = Vec::new();
    for spec in &FILES[..4] {
        locks.push(read_locked(&root, spec, None)?);
    }
    let mut raw = Vec::with_capacity(PACK);
    read_locked(&root, &FILES[4], None)?
        .read_to_end(&mut raw)
        .map_err(|_| INVALID)?;
    let mut assets = Vec::with_capacity(ASSETS);
    let mut pos = 0;
    for _ in 0..ASSETS {
        let n = word(&raw, pos)?;
        let m = dword(&raw, pos + 2)?;
        pos += 6;
        let key =
            std::str::from_utf8(raw.get(pos..pos + n).ok_or(INVALID)?).map_err(|_| INVALID)?;
        pos += n;
        let bytes = raw.get(pos..pos + m).ok_or(INVALID)?;
        assets.push((key.to_owned(), bytes.to_vec()));
        pos += m;
    }
    if pos != PACK {
        return Err(INVALID);
    }
    Ok(Runtime {
        dir: root,
        assets,
        _locks: locks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hides_unstable_and_unattainable_download_etas() {
        assert_eq!(download_eta(0, 4), None);
        assert_eq!(download_eta(2 * 1024 * 1024, 4), None);
        assert_eq!(download_eta(ARCHIVE / 2, 2), None);
        assert_eq!(download_eta(ARCHIVE / 2, 9), Some(9));
        assert_eq!(download_eta(ARCHIVE / 2, 305), None);
        assert_eq!(download_eta(ARCHIVE, 9), None);
    }
}
