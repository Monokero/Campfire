use super::{Asset, Task, helper, progress::Meter, proxy::Route};
use crate::builds::IsolatedHelper;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};
use url::Url;
pub(super) mod range;

#[derive(Debug, Clone, Copy)]
pub(super) struct Issue {
    pub msg: &'static str,
    pub retry: bool,
}
impl From<&'static str> for Issue {
    fn from(msg: &'static str) -> Self {
        Self { msg, retry: false }
    }
}
type Result<T> = std::result::Result<T, Issue>;
const OFFLINE: &str = "无法连接官方资源，请检查网络和代理或使用离线包。 [V-NET]";
const BLOCKED: &str = "官方资源的跳转地址无法确认，已停止。请使用离线包。 [V-REDIRECT]";
const CURL: &str = "无法运行 Windows 下载工具，请检查系统或使用离线包。 [V-CURL]";
const STALLED: &str = "下载连续 60 秒没有进展。请稍后重试或使用离线包。 [V-IDLE]";

fn temporary(msg: &'static str) -> Issue {
    Issue { msg, retry: true }
}
pub(super) fn failure(code: i32, http: u16, bytes: u64) -> Issue {
    match code {
        5 => temporary("代理地址无法解析，请检查代理。 [V-C05]"),
        6 => temporary("官方资源域名无法解析，请检查网络。 [V-C06]"),
        7 => temporary("无法建立连接，请检查网络和代理。 [V-C07]"),
        22 => match http {
            403 => "官方资源拒绝了请求，请稍后重试或使用离线包。 [V-H403]".into(),
            404 => "官方资源暂不可用，请使用同版本离线包。 [V-H404]".into(),
            407 => "当前代理需要身份验证，请使用离线包。 [V-H407]".into(),
            429 => "官方服务正在限流，请稍后再试。 [V-H429]".into(),
            408 | 500 | 502 | 503 | 504 => {
                temporary("官方资源暂时没有响应，请稍后再试。 [V-SERVER]")
            }
            _ => "官方服务未提供下载，请稍后重试或使用离线包。 [V-C22]".into(),
        },
        23 => "无法保存下载文件，请检查磁盘空间和写入权限。 [V-C23]".into(),
        28 if bytes == 0 => temporary("连接或等待官方资源超时，请检查网络和代理。 [V-C28]"),
        28 => temporary(STALLED),
        35 | 60 | 77 => "HTTPS 安全连接或证书校验失败，已停止下载。 [V-TLS]".into(),
        63 => "文件超过官方指定大小，已拒绝安装。 [V-C63]".into(),
        97 => "当前代理连接失败，请检查代理或使用离线包。 [V-C97]".into(),
        16 | 18 | 52 | 55 | 56 | 92 => temporary("下载中断，请重试或使用离线包。 [V-INTERRUPTED]"),
        _ => OFFLINE.into(),
    }
}
fn allowed(uri: &str) -> Result<Url> {
    if uri.len() > 8192 || uri.contains(['\n', '\r', '\\', '"']) {
        return Err(BLOCKED.into());
    }
    let url = Url::parse(uri).map_err(|_| BLOCKED)?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
    {
        return Err(BLOCKED.into());
    }
    Ok(url)
}
// A full 200 on a Range request exceeds the remaining-byte curl limit
// before we can inspect it. Never append it or silently trust an old curl
// that cannot report Content-Range. The next attempt starts from zero.
fn restart_reason(offset: u64, code: u16, exit: i32, span: &str) -> Option<&'static str> {
    if offset == 0 {
        return None;
    }
    match code {
        416 => Some(range::RESET),
        200 if exit == 63 => Some("服务器不支持续传。请重试或使用离线包。 [V-FULL]"),
        206 if span.is_empty() || span == "%header{content-range}" => {
            Some("当前下载工具或服务器无法确认续传范围。 [V-HEADER]")
        }
        _ => None,
    }
}
/// Follow each HTTPS hop explicitly. Windows' bypass list applies per host;
/// never pass a signed redirect, credentials or proxy settings on argv.
pub(super) fn get(asset: &Asset, prefix: &Path, task: &Task, attempt: u8) -> Result<()> {
    let offset = super::prefix_size(prefix, asset)?;
    let response = prefix.with_extension("response");
    let file = response.as_path();
    let route = Route::current()?;
    let mut url = allowed(&asset.url())?;
    for _ in 0..=4 {
        task.check()?;
        let mut command = helper("curl.exe").map_err(|_| CURL)?;
        route.apply(&mut command, url.host_str().ok_or(BLOCKED)?);
        command.arg("-q");
        if offset > 0 {
            command.args(["--range", &format!("{offset}-")]);
        }
        command.args([
                "--silent",
                "--fail",
                "--globoff",
                "--no-location",
                "--proto",
                "=https",
                "--connect-timeout",
                "20",
                "--speed-limit",
                "1",
                "--speed-time",
                "60",
                "--max-time",
                "3600",
                "--max-filesize",
                &(asset.size-offset).to_string(),
                "--write-out",
                if offset>0{"%{response_code}\n%header{content-range}\n%header{content-length}\n%{redirect_url}"}else{"%{response_code}\n\n\n%{redirect_url}"},
                "--output",
            ])
            .arg(file)
            .args(["--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut helper = IsolatedHelper::start(command, 256 * 1024 * 1024).map_err(|_| CURL)?;
        let mut pipe = helper.process.stdin.take().ok_or(CURL)?;
        writeln!(
            pipe,
            "url = {}",
            serde_json::to_string(url.as_str()).map_err(|_| BLOCKED)?
        )
        .map_err(|_| CURL)?;
        drop(pipe);
        let output = helper.process.stdout.take().ok_or(CURL)?;
        let reader = thread::Builder::new()
            .spawn(move || {
                let mut text = String::new();
                output
                    .take(8704)
                    .read_to_string(&mut text)
                    .ok()
                    .map(|_| text)
            })
            .map_err(|_| CURL)?;
        let mut meter = Meter::default();
        let start = Instant::now();
        let mut last = start;
        let mut previous = 0;
        let status = loop {
            task.check()?;
            if let Some(exit) = helper.process.try_wait().map_err(|_| CURL)? {
                break exit;
            }
            let n = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
            if n > asset.size {
                return Err(failure(63, 0, n));
            }
            if n > previous {
                last = Instant::now();
                previous = n
            }
            if last.elapsed() >= Duration::from_secs(65) {
                return Err(temporary(STALLED));
            }
            meter.tick(
                task,
                asset.part,
                asset.offset + offset,
                attempt,
                start.elapsed().as_millis() as u64,
                n.min(asset.size - offset),
            );
            thread::sleep(Duration::from_millis(150));
        };
        let info = reader.join().ok().flatten().ok_or(BLOCKED)?;
        let mut fields = info.splitn(4, '\n').map(str::trim);
        let code = fields
            .next()
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let span = fields.next().unwrap_or_default();
        let length = fields.next().unwrap_or_default();
        let next = fields.next().unwrap_or_default();
        let received = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        let exit = status.code().unwrap_or(-1);
        if let Some(reason) = restart_reason(offset, code, exit, span) {
            range::save(range::Write::Restart, prefix, file, offset, task)?;
            return Err(temporary(reason));
        }
        let fault = (!status.success()).then(|| failure(exit, code, received));
        if let Some(issue) = fault
            && (!issue.retry || received == 0 || !matches!(code, 200 | 206))
        {
            return Err(issue);
        }
        match code {
            200 | 206 => {
                let mode = range::classify(
                    offset,
                    asset.size,
                    code,
                    span,
                    length,
                    received,
                    fault.is_some(),
                )?;
                range::save(mode, prefix, file, offset, task)?;
                if file.exists() {
                    fs::remove_file(file).map_err(|_| super::FAILED)?;
                }
                if let Some(issue) = fault
                    && fs::metadata(prefix).map_err(|_| super::FAILED)?.len() < asset.size
                {
                    return Err(issue);
                }
                return Ok(());
            }
            301 | 302 | 303 | 307 | 308 => {
                url = allowed(next.trim())?;
                if file.exists() {
                    fs::remove_file(file).map_err(|_| super::FAILED)?;
                }
            }
            _ => return Err(failure(22, code, previous)),
        }
    }
    Err(BLOCKED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_or_rejected_ranges_restart_only_from_nonzero() {
        for (http, exit, header, code) in [
            (416, 22, "bytes */10", "V-H416"),
            (200, 63, "", "V-FULL"),
            (206, 0, "", "V-HEADER"),
            (206, 0, "%header{content-range}", "V-HEADER"),
        ] {
            assert!(
                restart_reason(5, http, exit, header)
                    .unwrap()
                    .contains(code)
            );
            assert!(restart_reason(0, http, exit, header).is_none());
        }
        assert!(restart_reason(5, 403, 22, "").is_none());
        assert!(restart_reason(5, 206, 0, "bytes 5-9/10").is_none());
        assert!(!failure(22, 403, 0).retry);
    }
    #[test]
    fn only_known_https_hops_and_transient_retries() {
        for bad in [
            "http://github.com/a",
            "https://github.com.probe.invalid/x",
            "https://127.0.0.1/x",
            "https://user@github.com/",
            "https://github.com:124/x",
        ] {
            assert!(allowed(bad).is_err())
        }
        assert!(
            allowed("https://release-assets.githubusercontent.com/synthetic?key=opaque").is_ok()
        );
        for code in [5, 6, 7, 18, 28, 56] {
            assert!(failure(code, 0, 0).retry)
        }
        for code in [23, 35, 60, 63, 97] {
            assert!(!failure(code, 0, 0).retry)
        }
        assert!(!failure(22, 403, 0).retry);
        assert!(failure(22, 503, 0).retry);
    }
}
