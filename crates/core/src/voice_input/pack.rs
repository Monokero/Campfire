//! Opt-in, independently installed Win64 resources. No request on startup.
//! See VOICE.md for provenance, licenses, and the exact native ABI.
#[cfg(test)]
pub(super) mod lab;
mod network;
mod progress;
mod proxy;
use crate::builds::{IsolatedHelper, helper_command, system_dir};
use campfire_protocol::voice_input::{InstallPart as Part, InstallStage as Stage};
pub use progress::{CANCELLED, Task};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    GetDiskFreeSpaceExW, MoveFileW,
};
type Result<T> = std::result::Result<T, &'static str>;
pub const MISSING: &str = "缺少本地语音包，请先安装后再开启。";
const BROKEN: &str = "语音包校验未通过，请重新安装。 [V-HASH]";
const FAILED: &str = "语音包写入失败，请检查磁盘空间和目录权限。 [V-IO]";
const SPACE: &str = "安装空间不足，请在语音包所在磁盘预留 550 MB。 [V-SPACE]";
const UNSAFE: &str = "安装目录包含链接或未知文件，请先检查离线包目录。 [V-FOLDER]";
const BUSY: &str = "语音资源正被占用或已改变，请稍后重试。 [V-BUSY]";
const EXTRACT: &str = "无法解开语音包，请检查 Windows tar 和磁盘空间。 [V-TAR]";
const RUNTIME: &str = "sherpa-onnx-v1.12.23-win-x64-shared-MD-Release";
const MODEL: &str = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17";
const FILES: [(&str, u64, &str); 5] = [
    (
        "model.int8.onnx",
        239233841,
        "C71F0CE00BEC95B07744E116345E33D8CBBE08CEF896382CF907BF4B51A2CD51",
    ),
    (
        "tokens.txt",
        315894,
        "F449EB28DC567533D7FA59BE34E2ABCA8784F771850C78A47FB731A31429A1DC",
    ),
    (
        "onnxruntime.dll",
        14474752,
        "A925FBB5FC0F8A7AB642178683B82CD40A6E05BDC9C389E348196357844D968A",
    ),
    (
        "sherpa-onnx-c-api.dll",
        3582976,
        "D32C9E35491E6B2DA50B52E9640B8435E234FB8CE8472AD4220DBB06DD5B0656",
    ),
    (
        "onnxruntime_providers_shared.dll",
        10752,
        "48EBD58FD064787677EEA381A0D11636E618490E9C45848212B2E636BCCB9CC5",
    ),
];

pub(super) struct Asset {
    name: &'static str,
    tag: &'static str,
    part: Part,
    size: u64,
    hash: &'static str,
    offset: u64,
}
impl Asset {
    fn url(&self) -> String {
        format!(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/{}/{}.tar.bz2",
            self.tag, self.name
        )
    }
}
const LIB_SIZE: u64 = 17473475;
const MODEL_SIZE: u64 = 163002883;
const TOTAL: u64 = LIB_SIZE + MODEL_SIZE;
fn check_space(root: &Path, needed: u64) -> Result<()> {
    let path: Vec<_> = root.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: 'path' is a live NUL-terminated string; only the available-
    // to-caller result is requested. A volume without quota information
    // will still go through normal write-error handling.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 && free < needed {
        return Err(SPACE);
    }
    Ok(())
}
const ASSETS: [Asset; 2] = [
    Asset {
        name: RUNTIME,
        tag: "v1.12.23",
        part: Part::Runtime,
        size: LIB_SIZE,
        offset: 0,
        hash: "CAEFC298F42FC2C5C3FF4E41082CA18DCD10ED06A758DDF53BFA3253AEBCD461",
    },
    Asset {
        name: MODEL,
        tag: "asr-models",
        part: Part::Model,
        size: MODEL_SIZE,
        offset: LIB_SIZE,
        hash: "7D1EFA2138A65B0B488DF37F8B89E3D91A60676E416F515B952358D83DFD347E",
    },
];
fn ordinary(m: &fs::Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}
fn directory(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && ordinary(&m))
    {
        return Err(UNSAFE);
    }
    Ok(())
}
fn checked_file(path: &Path, size: u64, expected: &str, task: Option<&Task>) -> Result<File> {
    let mut input = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                MISSING
            } else {
                BUSY
            }
        })?;
    let m = input.metadata().map_err(|_| BUSY)?;
    if !m.is_file() || !ordinary(&m) {
        return Err(UNSAFE);
    }
    if m.len() != size {
        return Err(BROKEN);
    }
    let mut hash = Sha256::new();
    let mut bytes = vec![0; 256 * 1024];
    loop {
        if let Some(t) = task {
            t.check()?
        }
        let n = input.read(&mut bytes).map_err(|_| BUSY)?;
        if n == 0 {
            break;
        }
        hash.update(&bytes[..n]);
    }
    if hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<String>()
        != expected
    {
        return Err(BROKEN);
    }
    Ok(input)
}
#[cfg(test)]
fn check(path: &Path, size: u64, hash: &str) -> Result<()> {
    checked_file(path, size, hash, None).map(drop)
}
pub fn verify(root: &Path) -> Result<()> {
    if root.is_file() {
        return Err(MISSING);
    }
    verify_files(root, None)
}
fn verify_files(root: &Path, task: Option<&Task>) -> Result<()> {
    directory(root)?;
    for (file, size, digest) in FILES {
        checked_file(&root.join(file), size, digest, task)?;
    }
    Ok(())
}
pub fn available() -> Option<PathBuf> {
    let local = campfire_protocol::directory().join("voice-pack");
    let portable = std::env::current_exe().ok()?.parent()?.join("voice-pack");
    [local, portable]
        .into_iter()
        .find(|p| FILES.iter().all(|(file, _, _)| p.join(file).is_file()))
}
#[derive(PartialEq, Eq, Clone)]
pub(super) struct Stamp(PathBuf, Vec<(u64, SystemTime)>);
impl Stamp {
    pub fn at(path: &Path) -> Option<Self> {
        let mut rows = Vec::new();
        for (name, _, _) in FILES {
            let m = path.join(name).symlink_metadata().ok()?;
            rows.push((m.len(), m.modified().ok()?));
        }
        Some(Self(path.to_owned(), rows))
    }
}
fn helper(name: &str) -> Result<Command> {
    helper_command(&system_dir().map_err(|_| FAILED)?.join(name)).map_err(|_| FAILED)
}
fn unpack(stage: &Path, archive: &Path, name: &str, task: &Task) -> Result<()> {
    let (prefix, count, files) = if name == MODEL {
        (MODEL, "1", &FILES[..2])
    } else {
        (
            "sherpa-onnx-v1.12.23-win-x64-shared-MD-Release/lib",
            "2",
            &FILES[2..],
        )
    };
    let mut cmd = helper("tar.exe").map_err(|_| EXTRACT)?;
    cmd.arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(stage)
        .args(["--strip-components", count])
        .args(files.iter().map(|(file, _, _)| format!("{prefix}/{file}")));
    let mut helper = IsolatedHelper::start(cmd, 512 * 1024 * 1024).map_err(|_| EXTRACT)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        task.check()?;
        if let Some(s) = helper.process.try_wait().map_err(|_| EXTRACT)? {
            return s.success().then_some(()).ok_or(EXTRACT);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(EXTRACT)
}
#[cfg(test)]
fn extract(stage: &Path, archive: &Path, name: &str) -> Result<()> {
    unpack(stage, archive, name, &Task::new())
}
fn move_new(from: &Path, to: &Path) -> Result<()> {
    let path = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (a, b) = (path(from), path(to));
    // SAFETY: two owned, terminated native paths. MoveFileW never replaces
    // an existing target. Both directories are under the same parent.
    if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(BUSY);
    }
    Ok(())
}
fn prefix_size(path: &Path, asset: &Asset) -> Result<u64> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Ok(m) if ordinary(&m) && m.is_file() && m.len() < asset.size => Ok(m.len()),
        _ => Err(BROKEN),
    }
}
/// An explicit retry only reuses complete, rehashed official archives.
/// The file remains locked against writes/removal until tar has finished.
fn retrieve(
    stage: &Path,
    cache: &Path,
    asset: &Asset,
    task: &Task,
    fetch: &mut Fetch<'_>,
) -> Result<()> {
    let archive = cache.join(format!("{}.tar.bz2", asset.name));
    let temp = stage.join("download.part");
    let part = asset.part;
    let offset = asset.offset;
    let done = offset + asset.size;
    task.check()?;
    task.update(Stage::Verifying, part, offset, 1);
    let mut attempt = 1;
    let guard = match checked_file(&archive, asset.size, asset.hash, Some(task)) {
        Ok(file) => file,
        Err(err @ (MISSING | BROKEN)) => {
            if err == BROKEN {
                fs::remove_file(&archive).map_err(|_| BUSY)?;
            }
            // Existing cached files already consume space on this volume.
            check_space(stage, asset.size + expanded_size(part))?;
            loop {
                task.check()?;
                task.update(
                    Stage::Connecting,
                    part,
                    offset + prefix_size(&temp, asset)?,
                    attempt,
                );
                match fetch(asset, &temp, task, attempt) {
                    Ok(()) => break,
                    Err(issue) if issue.retry && attempt < 3 => {
                        let response = temp.with_extension("response");
                        if response.exists() {
                            fs::remove_file(response).map_err(|_| FAILED)?
                        }
                        attempt += 1;
                        let prefix = prefix_size(&temp, asset)?;
                        task.retry(part, offset + prefix, attempt, issue.msg);
                        for _ in 0..(attempt - 1) * 10 {
                            task.check()?;
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                    Err(issue) => return Err(issue.msg),
                }
            }
            task.update(Stage::Verifying, part, done, attempt);
            checked_file(&temp, asset.size, asset.hash, Some(task))?;
            move_new(&temp, &archive)?;
            checked_file(&archive, asset.size, asset.hash, Some(task))?
        }
        Err(e) => return Err(e),
    };
    task.check()?;
    check_space(stage, expanded_size(part))?;
    task.update(Stage::Extracting, part, done, attempt);
    let result = unpack(stage, &archive, asset.name, task);
    drop(guard);
    result
}

fn expanded_size(part: Part) -> u64 {
    let files = if part == Part::Runtime {
        &FILES[2..]
    } else {
        &FILES[..2]
    };
    files.iter().map(|f| f.1).sum::<u64>() + 1024 * 1024
}
type Snapshot = Vec<(String, u64, SystemTime)>;
fn describe(path: &Path) -> Result<Option<Snapshot>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if ordinary(&m) && m.is_dir() => {}
        _ => return Err(UNSAFE),
    }
    let mut info = Vec::new();
    for item in fs::read_dir(path).map_err(|_| BUSY)? {
        let file = item.map_err(|_| BUSY)?.path();
        let name = file.file_name().and_then(|s| s.to_str()).ok_or(UNSAFE)?;
        let meta = file.symlink_metadata().map_err(|_| BUSY)?;
        if !ordinary(&meta)
            || !meta.is_file()
            || !(name == "VOICE.md" || FILES.iter().any(|f| f.0 == name))
        {
            return Err(UNSAFE);
        }
        info.push((name.into(), meta.len(), meta.modified().map_err(|_| BUSY)?));
    }
    info.sort();
    Ok(Some(info))
}
fn clean_known(dir: &Path, old: &Snapshot) {
    if describe(dir).ok().flatten().as_ref() == Some(old) {
        for (name, _, _) in old {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir);
    }
}
fn replace(
    stage: &Path,
    target: &Path,
    old: Option<Snapshot>,
    backup: &Path,
    task: &Task,
) -> Result<()> {
    if describe(target)? != old {
        return Err(BUSY);
    }
    task.commit()?;
    let Some(info) = old else {
        return move_new(stage, target);
    };
    move_new(target, backup)?;
    if move_new(stage, target).is_err() {
        return match move_new(backup, target) {
            Ok(()) => Err(BUSY),
            Err(_) => Err("目标目录被其他任务占用。旧语音包保留在本机备份目录。 [V-RESTORE]"),
        };
    }
    clean_known(backup, &info);
    Ok(())
}
type Fetch<'a> =
    dyn FnMut(&Asset, &Path, &Task, u8) -> std::result::Result<(), network::Issue> + 'a;
fn run(root: &Path, task: &Task, fetch: &mut Fetch<'_>) -> Result<()> {
    directory(root)?;
    let cache = root.join("voice-download-cache");
    match fs::create_dir(&cache) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(FAILED),
    }
    directory(&cache)?;
    let _lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(cache.join("install.lock"))
        .map_err(|e| {
            if e.raw_os_error() == Some(32) {
                BUSY
            } else {
                FAILED
            }
        })?;
    let target = root.join("voice-pack");
    let old = describe(&target)?;
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| FAILED)?;
    let nonce = u128::from_ne_bytes(bytes);
    let stage = root.join(format!("voice-staging-{nonce:x}"));
    let backup = root.join(format!("voice-old-{nonce:x}"));
    fs::create_dir(&stage).map_err(|_| FAILED)?;
    let result = (|| {
        for asset in &ASSETS {
            retrieve(&stage, &cache, asset, task, fetch)?
        }
        task.update(Stage::Verifying, Part::Pack, TOTAL, 1);
        verify_files(&stage, Some(task))?;
        let mut doc = File::create_new(stage.join("VOICE.md")).map_err(|_| FAILED)?;
        doc.write_all(include_bytes!("VOICE.md"))
            .and_then(|()| doc.sync_all())
            .map_err(|_| FAILED)?;
        drop(doc);
        if !describe(&stage)?.is_some_and(|info| info.len() == FILES.len() + 1) {
            return Err(UNSAFE);
        }
        replace(&stage, &target, old, &backup, task)?;
        for asset in ASSETS {
            let _ = fs::remove_file(cache.join(format!("{}.tar.bz2", asset.name)));
        }
        Ok(())
    })();
    if result.is_err() && directory(&stage).is_ok() {
        for file in
            FILES
                .iter()
                .map(|f| f.0)
                .chain(["download.part", "download.response", "VOICE.md"])
        {
            let _ = fs::remove_file(stage.join(file));
        }
        let _ = fs::remove_dir(&stage);
    }
    result
}
pub fn install(task: &Task) -> Result<()> {
    run(&campfire_protocol::directory(), task, &mut network::get)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disk_quota_can_be_checked_without_filling_the_drive() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(check_space(root, u64::MAX), Err(SPACE));
        assert_eq!(check_space(root, 0), Ok(()));
    }
    #[test]
    fn rejects_missing_or_corrupt_files() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert_eq!(
            check(&file, file.metadata().unwrap().len(), "not-a-digest"),
            Err(BROKEN)
        );
        assert_eq!(verify(&file), Err(MISSING));
    }
    #[test]
    #[ignore = "explicit isolated offline archives only"]
    fn extract_local() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tools/voice");
        let dest = source.join("voice-pack");
        fs::create_dir_all(&dest).unwrap();
        for n in [RUNTIME, MODEL] {
            extract(&dest, &source.join(format!("{n}.tar.bz2")), n).unwrap();
        }
        verify(&dest).unwrap();
        fs::write(dest.join("VOICE.md"), include_bytes!("VOICE.md")).unwrap();
    }
}
