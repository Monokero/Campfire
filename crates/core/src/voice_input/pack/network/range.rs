//! A prefix never leaves this installation's random staging directory.
//! A separate response file prevents a proxy ignoring Range from corrupting
//! a prefix, and a whole-archive digest remains mandatory before extraction.
use super::{Issue, Result};
use crate::voice_input::pack::{FAILED, Task, move_new};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write as _},
    path::Path,
};
const INVALID: &str = "续传响应与官方文件大小不符，已停止安装。 [V-RANGE]";
pub(in crate::voice_input::pack) const RESET: &str =
    "服务器无法续传，请重试或使用离线包。 [V-H416]";

#[derive(Debug, PartialEq, Eq)]
pub(in crate::voice_input::pack) enum Write {
    Replace,
    Append,
    Restart,
}

fn number(text: &str) -> Result<u64> {
    if !text.bytes().all(|c| c.is_ascii_digit()) {
        return Err(INVALID.into());
    }
    text.parse().map_err(|_| Issue::from(INVALID))
}

pub(in crate::voice_input::pack) fn classify(
    offset: u64,
    total: u64,
    http: u16,
    range: &str,
    length: &str,
    bytes: u64,
    interrupted: bool,
) -> Result<Write> {
    if total == 0 || offset >= total {
        return Err(INVALID.into());
    }
    if http == 416 && offset > 0 {
        return Ok(Write::Restart);
    }
    let (action, expected) = match http {
        200 if range.is_empty() => (Write::Replace, total),
        206 if offset > 0 => {
            let value = range.strip_prefix("bytes ").ok_or(INVALID)?;
            let (span, size) = value.split_once('/').ok_or(INVALID)?;
            let (first, last) = span.split_once('-').ok_or(INVALID)?;
            if number(first)? != offset || number(last)? != total - 1 || number(size)? != total {
                return Err(INVALID.into());
            }
            (Write::Append, total - offset)
        }
        _ => return Err(INVALID.into()),
    };
    if (!length.is_empty() && number(length)? != expected)
        || bytes == 0
        || bytes > expected
        || (!interrupted && bytes != expected)
    {
        return Err(INVALID.into());
    }
    Ok(action)
}

pub(in crate::voice_input::pack) fn save(
    mode: Write,
    prefix: &Path,
    body: &Path,
    offset: u64,
    task: &Task,
) -> Result<()> {
    task.check()?;
    if mode == Write::Append {
        let mut input = File::open(body).map_err(|_| FAILED)?;
        let mut out = OpenOptions::new()
            .append(true)
            .open(prefix)
            .map_err(|_| FAILED)?;
        if out.metadata().map_err(|_| FAILED)?.len() != offset {
            return Err(INVALID.into());
        }
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            task.check()?;
            let n = input.read(&mut buf).map_err(|_| FAILED)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|_| FAILED)?;
        }
    } else {
        if offset != 0 {
            fs::remove_file(prefix).map_err(|_| FAILED)?
        }
        if mode == Write::Replace {
            move_new(body, prefix)?
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_start_total_length_and_false_success() {
        for (range, length, n) in [
            ("bytes 2-8/9", "7", 7),
            ("bytes 3-8/10", "6", 6),
            ("bytes 3-7/9", "5", 5),
            ("bytes 3-8/9", "5", 6),
            ("bytes 3-8/9", "6", 4),
            ("bytes 3-8/9", "6", 7),
            ("bytes 3-8/9", "6", 0),
            ("bytes 3-8/9", "xx", 6),
            ("bytes 3-8/9,other", "6", 6),
        ] {
            assert!(classify(3, 9, 206, range, length, n, false).is_err())
        }
        assert_eq!(
            classify(3, 9, 206, "bytes 3-8/9", "6", 6, false).ok(),
            Some(Write::Append)
        );
        assert_eq!(
            classify(3, 9, 206, "bytes 3-8/9", "6", 2, true).ok(),
            Some(Write::Append)
        );
        assert_eq!(
            classify(3, 9, 200, "", "9", 9, false).ok(),
            Some(Write::Replace)
        );
        assert!(classify(3, 9, 200, "", "6", 6, false).is_err());
        assert!(classify(3, 9, 200, "bytes 3-8/9", "9", 9, false).is_err());
        assert_eq!(
            classify(3, 9, 416, "bytes */9", "", 0, false).ok(),
            Some(Write::Restart)
        );
        assert!(classify(0, 9, 416, "", "", 0, false).is_err());
        assert!(classify(0, 9, 206, "bytes 0-8/9", "9", 9, false).is_err());
    }
    #[test]
    fn appends_only_a_vetted_response_and_replaces_ignored_ranges() {
        let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.tools");
        fs::create_dir_all(&tools).unwrap();
        let dir = tools.join(format!("voice-range-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let prefix = dir.join("partial");
        let body = dir.join("response");
        fs::write(&prefix, b"abc").unwrap();
        fs::write(&body, b"def").unwrap();
        save(Write::Append, &prefix, &body, 3, &Task::new()).unwrap();
        assert_eq!(fs::read(&prefix).unwrap(), b"abcdef");
        fs::write(&body, b"uvwxyz").unwrap();
        save(Write::Replace, &prefix, &body, 6, &Task::new()).unwrap();
        assert_eq!(fs::read(&prefix).unwrap(), b"uvwxyz");
        let cancel = Task::new();
        cancel.cancel();
        assert!(save(Write::Restart, &prefix, &body, 6, &cancel).is_err());
        assert_eq!(fs::read(&prefix).unwrap(), b"uvwxyz");
        save(Write::Restart, &prefix, &body, 6, &Task::new()).unwrap();
        assert!(!prefix.exists());
        fs::remove_dir(&dir).unwrap();
    }
}
