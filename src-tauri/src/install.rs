//! Per-user, in-place distribution. Only a packaged workbench stages files.
//! Development, Keth, CLI and the live user's existing daemon are left alone.
use semver::Version;
use std::{
    env, fs, io,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{self, Command},
    ptr,
};
use windows_sys::{
    Win32::{
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        UI::WindowsAndMessaging::{MB_ICONWARNING, MessageBoxW},
    },
    w,
};

const UI: &str = "campfire.exe";
const CORE: &str = "campfire-core.exe";
const NOTICE: &str = "THIRD-PARTY-NOTICES.txt";
const DEMO: &str = "克斯清单演示.exe";
const FILES: [&str; 6] = [UI, CORE, "START.txt", "poe2-act1-2.md", "LICENSE", NOTICE];
const PREVIEW: bool = !env!("CARGO_PKG_VERSION_PRE").is_empty();

fn version(path: &Path) -> io::Result<Version> {
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    // SAFETY: Win32 receives a terminated path and its requested buffer size.
    // The product string is read from this owned block, never from a loaded DLL.
    unsafe {
        let n = GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut());
        if !(1..=1024 * 1024).contains(&n) {
            return Err(invalid());
        }
        let mut block = vec![0u32; n.div_ceil(4) as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, n, block.as_mut_ptr().cast()) == 0 {
            return Err(invalid());
        }
        for lang in [
            w!(r"\StringFileInfo\040904b0\ProductVersion"),
            w!(r"\StringFileInfo\000004b0\ProductVersion"),
        ] {
            let mut size = 0;
            let mut value = ptr::null_mut();
            if VerQueryValueW(block.as_ptr().cast(), lang, &mut value, &mut size) != 0
                && !value.is_null()
                && (2..128).contains(&size)
                && (value as usize) >= block.as_ptr() as usize
                && (value as usize) + size as usize * 2 <= block.as_ptr() as usize + n as usize
                && value.cast::<u16>().is_aligned()
            {
                let text = std::slice::from_raw_parts(value.cast::<u16>(), size as usize - 1);
                return Version::parse(&String::from_utf16_lossy(text)).map_err(|_| invalid());
            }
        }
    }
    Err(invalid())
}

fn files() -> impl Iterator<Item = &'static str> {
    FILES.into_iter().chain(PREVIEW.then_some(DEMO))
}

fn remove_staged(dir: &Path) {
    // Never recursively delete a user's directory or unknown files.
    for name in files() {
        let _ = fs::remove_file(dir.join(name));
    }
    let _ = fs::remove_dir(dir);
}

fn install(source: &Path, target: &Path, data: &Path) -> io::Result<()> {
    let current = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    let exists = target.try_exists()?;
    if exists {
        if target.symlink_metadata()?.file_type().is_symlink() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let prior = version(&target.join(UI))?;
        if version(&target.join(CORE))? != prior {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Opening an older downloaded launcher should reopen the newer app.
        if prior >= current {
            return Ok(());
        }
    }
    // Exclusive only for a real replacement. Never kill an older daemon.
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.join("daemon.lock"))?;
    lock.try_lock().map_err(|_| io::ErrorKind::ResourceBusy)?;
    let stage = target.with_extension(format!("stage-{}", process::id()));
    let backup = target.with_extension(format!("old-{}", process::id()));
    fs::create_dir(&stage)?;
    let result = (|| {
        for name in files() {
            let from = source.join(name);
            if !from.symlink_metadata()?.is_file() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let dest = stage.join(name);
            fs::copy(from, &dest)?;
            if name.ends_with(".exe") && version(&dest)? != current {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        if exists {
            fs::rename(target, &backup)?;
        }
        if let Err(error) = fs::rename(&stage, target) {
            if exists {
                fs::rename(&backup, target)?;
            }
            return Err(error);
        }
        if exists {
            remove_staged(&backup);
        }
        Ok(())
    })();
    if result.is_err() {
        remove_staged(&stage);
    }
    result
}

pub fn launch(background: bool, install_only: bool) -> io::Result<bool> {
    let source = env::current_exe()?
        .parent()
        .ok_or(io::ErrorKind::NotFound)?
        .to_owned();
    if !source.join(NOTICE).is_file() {
        return if background || install_only {
            Err(io::ErrorKind::NotFound.into())
        } else {
            Ok(false)
        };
    }
    let data = campfire_protocol::directory();
    fs::create_dir_all(&data)?;
    let root = if env::var_os("CAMPFIRE_DATA_DIR").is_some() {
        data.clone()
    } else {
        PathBuf::from(env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?).join("Campfire")
    };
    let target = root.join(if PREVIEW { "app-preview" } else { "app" });
    let installed = target.exists() && target.canonicalize()? == source.canonicalize()?;
    if installed && !background {
        return Ok(install_only);
    }
    if !installed {
        install(&source, &target, &data)?;
    }
    // Use the same per-channel paths, lock and version gate for a quiet
    // refresh. No workbench, daemon, log reader or model starts in this mode.
    if install_only {
        return Ok(true);
    }
    Command::new(target.join(if background { CORE } else { UI }))
        .current_dir(target)
        .spawn()?;
    Ok(true)
}

pub fn failed(background: bool) -> ! {
    if !background {
        // SAFETY: literal, NUL-terminated message strings; no window handle.
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                w!(
                    "暂时无法启动新版。请从托盘完全退出旧版篝火或清单演示，确认已解压所有文件后重试。"
                ),
                w!("篝火 · Campfire"),
                MB_ICONWARNING,
            );
        }
    }
    process::exit(1)
}
