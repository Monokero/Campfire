//! Explicitly ignored QA driver. Uses copies of the pinned release archives.
//! Only "online" and "online_tail" invoke curl. Never supply a network URL.
use super::*;
use std::env;

pub fn scenario() -> (String, PathBuf) {
    let name = env::var("CAMPFIRE_QA_VOICE_CASE").unwrap();
    assert!(matches!(
        name.as_str(),
        "normal"
            | "online_tail"
            | "resume"
            | "bad_range"
            | "ignored_range"
            | "range_reset"
            | "slow"
            | "cancel"
            | "retry"
            | "offline"
            | "damaged"
            | "http"
            | "disk"
            | "extract"
            | "preserve"
            | "recovery"
            | "timeout"
            | "online"
            | "cache"
            | "corrupt_cache"
            | "concurrent"
    ));
    let root = campfire_protocol::directory();
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
    fs::create_dir_all(&tools).unwrap();
    assert!(root.is_absolute() && !root.exists());
    assert!(
        root.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("voice-qa-")
    );
    assert_eq!(
        root.parent().unwrap().canonicalize().unwrap(),
        tools.canonicalize().unwrap()
    );
    fs::create_dir(&root).unwrap();
    if matches!(name.as_str(), "online" | "online_tail") {
        assert_eq!(env::var("CAMPFIRE_TEST_VOICE_DOWNLOAD").as_deref(), Ok("1"))
    }
    (name, root)
}
pub fn run_case(case: &str, root: &Path, task: &Task) -> Result<()> {
    assert_ne!(case, "online");
    let source = PathBuf::from(env::var_os("CAMPFIRE_QA_VOICE_SOURCE").unwrap());
    directory(&source)?;
    let mut trace = OpenOptions::new()
        .append(true)
        .create(true)
        .open(root.join("requests.txt"))
        .unwrap();
    if case == "corrupt_cache" {
        let cache = root.join("voice-download-cache");
        fs::create_dir(&cache).unwrap();
        fs::write(cache.join(format!("{RUNTIME}.tar.bz2")), b"incomplete").unwrap();
    }
    run(root, task, &mut |asset, path, task, attempt| {
        writeln!(trace, "{:?} {attempt}", asset.part).unwrap();
        let model = asset.part == Part::Model;
        let input = source.join(format!("{}.tar.bz2", asset.name));
        let failure = match case {
            "http" | "recovery" => Some(network::failure(22, 403, 0)),
            "disk" => Some(network::failure(23, 0, 0)),
            "offline" => Some(network::failure(-1, 0, 0)),
            "timeout" => Some(network::failure(28, 0, 1024)),
            "extract" => Some(
                unpack(path.parent().unwrap(), path, asset.name, task)
                    .unwrap_err()
                    .into(),
            ),
            "retry" if attempt == 1 => Some(network::failure(18, 200, 99)),
            "cache" if model => Some(network::failure(-1, 0, 0)),
            "preserve" | "damaged" if model => {
                fs::write(path, b"incomplete").unwrap();
                return Ok(());
            }
            _ => None,
        };
        if let Some(issue) = failure {
            return Err(issue);
        }
        if matches!(
            case,
            "online_tail" | "resume" | "bad_range" | "ignored_range" | "range_reset"
        ) {
            use network::range::{classify, save};
            use std::io::{Seek, SeekFrom};
            let offset = asset.size - 32768;
            let mut approved = File::open(&input).unwrap();
            if attempt == 1 {
                let mut partial = File::create_new(path).unwrap();
                assert_eq!(
                    std::io::copy(&mut approved.take(offset), &mut partial).unwrap(),
                    offset
                );
                return Err(network::failure(18, 200, offset));
            }
            if case == "online_tail" {
                assert_eq!(env::var("CAMPFIRE_TEST_VOICE_DOWNLOAD").as_deref(), Ok("1"));
                // Never fall back to another full download during a live range probe.
                if attempt != 2 || super::prefix_size(path, asset)? != offset {
                    return Err("未重试小范围探测。".into());
                }
                return network::get(asset, path, task, attempt);
            }
            if attempt == 2 {
                let full = case == "ignored_range";
                let body = path.with_extension("response");
                let mut out = File::create_new(&body).unwrap();
                if !full {
                    approved.seek(SeekFrom::Start(offset)).unwrap();
                }
                let bytes = std::io::copy(&mut approved, &mut out).unwrap();
                drop(out);
                let span = if full {
                    String::new()
                } else {
                    format!(
                        "bytes {}-{}/{}",
                        offset + u64::from(case == "bad_range"),
                        asset.size - 1,
                        asset.size
                    )
                };
                let http = match case {
                    "ignored_range" => 200,
                    "range_reset" => 416,
                    _ => 206,
                };
                let mode = classify(
                    offset,
                    asset.size,
                    http,
                    &span,
                    &bytes.to_string(),
                    bytes,
                    false,
                )?;
                save(mode, path, &body, offset, task)?;
                if body.exists() {
                    fs::remove_file(&body).unwrap()
                }
                if http == 416 {
                    return Err(network::Issue {
                        msg: network::range::RESET,
                        retry: true,
                    });
                }
                return Ok(());
            }
        }
        if case == "slow" || case == "cancel" && model {
            let mut file = File::open(input).unwrap();
            let mut out = File::create_new(path).unwrap();
            let mut buf = vec![0; if model { 2 * 1024 * 1024 } else { 128 * 1024 }];
            let mut meter = progress::Meter::default();
            let mut n = 0;
            let start = Instant::now();
            loop {
                task.check()?;
                let got = file.read(&mut buf).unwrap();
                if got == 0 {
                    break;
                }
                out.write_all(&buf[..got]).unwrap();
                n += got as u64;
                meter.tick(
                    task,
                    asset.part,
                    asset.offset,
                    attempt,
                    start.elapsed().as_millis() as u64,
                    n,
                );
                thread::sleep(Duration::from_millis(85));
            }
        } else {
            fs::copy(input, path).unwrap();
        }
        Ok(())
    })
}
