//! Opt-in, independently installed Win64 resources. No request on startup.
//! See VOICE.md for provenance, licenses, and the exact native ABI.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, &'static str>;

pub const MISSING: &str = "缺少本地语音包，请先安装后再开启。";
const BROKEN: &str = "语音包校验未通过，请重新安装。";
const FAILED: &str = "未能安装语音包，请检查磁盘空间和写入权限。";
const NETWORK: &str = "语音包下载失败，请检查网络后重试，或使用离线包。";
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

fn check(path: &Path, size: u64, expected: &str) -> Result<()> {
    let m = path.symlink_metadata().map_err(|_| MISSING)?;
    if !m.is_file() || m.len() != size {
        return Err(BROKEN);
    }
    let mut input = File::open(path).map_err(|_| BROKEN)?;
    let mut hash = Sha256::new();
    let mut bytes = vec![0; 128 * 1024];
    loop {
        let n = input.read(&mut bytes).map_err(|_| BROKEN)?;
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
    Ok(())
}

pub fn verify(root: &Path) -> Result<()> {
    if !root.is_absolute() {
        return Err(BROKEN);
    }
    for (file, size, digest) in FILES {
        check(&root.join(file), size, digest)?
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

fn system(exe: &str) -> Result<Command> {
    let root = std::env::var_os("SystemRoot").ok_or(FAILED)?;
    let mut c = Command::new(Path::new(&root).join("System32").join(exe));
    c.creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .env_remove("SSLKEYLOGFILE")
        .env_remove("QLOGDIR")
        .env_remove("TAR_OPTIONS");
    Ok(c)
}

fn extract(stage: &Path, archive: &Path, name: &str) -> Result<()> {
    let (prefix, count, files) = if name == MODEL {
        (MODEL, "1", &FILES[..2])
    } else {
        (
            "sherpa-onnx-v1.12.23-win-x64-shared-MD-Release/lib",
            "2",
            &FILES[2..],
        )
    };
    let ok = system("tar.exe")?
        .args(["-xf"])
        .arg(archive)
        .arg("-C")
        .arg(stage)
        .args(["--strip-components", count])
        .args(files.iter().map(|(f, _, _)| format!("{prefix}/{f}")))
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        Ok(())
    } else {
        Err("无法解开语音包，请检查 Windows tar 工具或使用离线包。")
    }
}

fn retrieve(stage: &Path, name: &str, tag: &str, size: u64, digest: &str) -> Result<()> {
    let archive = stage.join("resources.tar.bz2");
    let url =
        format!("https://github.com/k2-fsa/sherpa-onnx/releases/download/{tag}/{name}.tar.bz2");
    // GitHub's public release URLs redirect to signed HTTPS asset URLs.
    let ok = system("curl.exe")?
        .args([
            "-q",
            "--silent",
            "--fail",
            "--location",
            "--max-redirs",
            "4",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "12",
            "--max-time",
            "420",
            "--retry",
            "1",
            "--retry-all-errors",
            "--max-filesize",
            &size.to_string(),
            "--output",
        ])
        .arg(&archive)
        .arg("--url")
        .arg(url)
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        return Err(NETWORK);
    }
    check(&archive, size, digest)?;
    extract(stage, &archive, name)?;
    fs::remove_file(archive).map_err(|_| FAILED)
}

pub fn install() -> Result<()> {
    let root = campfire_protocol::directory();
    let stage = root.join(format!("voice-staging-{}", std::process::id()));
    fs::create_dir(&stage).map_err(|_| FAILED)?;
    let result = (|| {
        retrieve(
            &stage,
            RUNTIME,
            "v1.12.23",
            17473475,
            "CAEFC298F42FC2C5C3FF4E41082CA18DCD10ED06A758DDF53BFA3253AEBCD461",
        )?;
        retrieve(
            &stage,
            MODEL,
            "asr-models",
            163002883,
            "7D1EFA2138A65B0B488DF37F8B89E3D91A60676E416F515B952358D83DFD347E",
        )?;
        verify(&stage)?;
        File::create(stage.join("VOICE.md"))
            .and_then(|mut f| f.write_all(include_bytes!("VOICE.md")))
            .map_err(|_| FAILED)?;
        let dest = root.join("voice-pack");
        if !dest.exists() {
            return fs::rename(&stage, &dest).map_err(|_| FAILED);
        }
        if !dest
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !m.is_symlink())
        {
            return Err(FAILED);
        }
        // Replace only known files, keep unrelated user files. Any interruption
        // leaves a pack that fails verification before any native library loads.
        for file in FILES.iter().map(|(name, _, _)| *name).chain(["VOICE.md"]) {
            fs::rename(stage.join(file), dest.join(file)).map_err(|_| FAILED)?;
        }
        verify(&dest)
    })();
    let _ = fs::remove_dir_all(&stage);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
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
