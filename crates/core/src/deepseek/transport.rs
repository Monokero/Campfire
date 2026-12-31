//! Fixed-origin requests through Windows' bundled curl. The child receives the
//! Authorization header and body through a pipe only, never argv or environment.
use campfire_protocol::credential;
use std::{
    env,
    io::{Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use crate::model::usage::Tokens;
pub struct Reply {
    pub result: Result<String, &'static str>,
    pub tokens: Option<Tokens>,
    pub partial: bool,
}
impl Reply {
    fn failed(code: &'static str) -> Self {
        Self {
            result: Err(code),
            tokens: None,
            partial: false,
        }
    }
}
const MAX: u64 = 256 * 1024;

pub struct Request {
    child: Option<Child>,
    result: Receiver<Reply>,
    deadline: Instant,
}

impl Request {
    pub fn failed(code: &'static str) -> Self {
        let (tx, result) = mpsc::channel();
        let _ = tx.send(Reply::failed(code));
        Self {
            child: None,
            result,
            deadline: Instant::now() + Duration::from_secs(1),
        }
    }
    pub fn start(key: String, payload: Option<String>) -> Result<Self, &'static str> {
        Self::send(key, payload, false)
    }
    pub(super) fn send(
        key: String,
        payload: Option<String>,
        search: bool,
    ) -> Result<Self, &'static str> {
        if !credential::valid(&key) {
            return Err("format");
        }
        let (base, protocol) = destination(&key)?;
        let test = payload.is_none();
        let endpoint = if test {
            "/models"
        } else if search {
            "/v1/tools/search"
        } else {
            "/chat/completions"
        };
        let seconds = if test { 10 } else { 30 };
        let mut cfg = format!("header = \"Authorization: Bearer {key}\"\n");
        if let Some(data) = payload {
            // JSON string quoting protects the curl-config boundary, including newlines,
            // quotes and backslashes. The serialized JSON body always starts with '{'.
            let escaped = serde_json::to_string(&data).map_err(|_| "failed")?;
            cfg.push_str("header = \"Content-Type: application/json\"\n");
            cfg.push_str("data-binary = ");
            cfg.push_str(&escaped);
            cfg.push('\n');
        }
        #[cfg(windows)]
        let mut command = {
            use std::os::windows::process::CommandExt;
            let sys = env::var_os("SystemRoot").ok_or("offline")?;
            let mut cmd = Command::new(std::path::Path::new(&sys).join("System32/curl.exe"));
            cmd.creation_flags(0x08000000);
            cmd
        };
        #[cfg(not(windows))]
        let mut command = Command::new("curl");
        let mut child = command
            .args([
                "-q",
                "--silent",
                "--noproxy",
                "*",
                "--proto",
                protocol,
                "--no-location",
                "--max-redirs",
                "0",
                "--connect-timeout",
                "5",
                "--max-time",
                &seconds.to_string(),
                "--max-filesize",
                &MAX.to_string(),
                "--write-out",
                "\n%{http_code}",
                "--config",
                "-",
                "--url",
                &format!("{base}{endpoint}"),
            ])
            .env_remove("SSLKEYLOGFILE")
            .env_remove("QLOGDIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "offline")?;
        let mut input = child.stdin.take().expect("piped input");
        let output = child.stdout.take().expect("piped output");
        let (tx, result) = mpsc::channel();
        let request = Self {
            child: Some(child),
            result,
            deadline: Instant::now() + Duration::from_secs(seconds + 1),
        };
        thread::Builder::new()
            .name("campfire-deepseek".into())
            .spawn(move || {
                let sent = input.write_all(cfg.as_bytes()).is_ok();
                drop(input);
                drop(cfg);
                let mut bytes = Vec::new();
                let reply = if sent
                    && output.take(MAX + 1).read_to_end(&mut bytes).is_ok()
                    && bytes.len() <= MAX as usize
                {
                    if search {
                        search_response(&bytes, &key)
                    } else {
                        parse(&bytes, &key, test)
                    }
                } else {
                    Reply::failed("offline")
                };
                let _ = tx.send(reply);
            })
            .map_err(|_| "offline")?;
        Ok(request)
    }
    pub fn poll(&mut self) -> Option<Reply> {
        if Instant::now() >= self.deadline {
            return Some(Reply::failed("timeout"));
        }
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return None,
                Ok(Some(status)) if status.success() => self.child = None,
                Ok(Some(status)) if status.code() == Some(28) => {
                    return Some(Reply::failed("timeout"));
                }
                _ => return Some(Reply::failed("offline")),
            }
        }
        match self.result.try_recv() {
            Ok(reply) => Some(reply),
            Err(mpsc::TryRecvError::Disconnected) => Some(Reply::failed("failed")),
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // Covers key change, mode switch, scene change, timeout and daemon shutdown.
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn destination(key: &str) -> Result<(String, &'static str), &'static str> {
    // The only test route needs an explicit isolated session, a numeric loopback
    // port and a synthetic key. A real key cannot be redirected by configuration.
    let test_key = key.starts_with("sk-test-");
    match env::var_os("CAMPFIRE_DEEPSEEK_TEST_PORT") {
        None if !test_key => Ok(("https://api.deepseek.com".into(), "=https")),
        Some(port)
            if test_key
                && env::var_os("CAMPFIRE_DATA_DIR")
                    .is_some_and(|p| std::path::Path::new(&p).is_absolute()) =>
        {
            let port = port
                .to_str()
                .and_then(|p| p.parse::<u16>().ok())
                .filter(|p| *p != 0)
                .ok_or("blocked")?;
            Ok((format!("http://127.0.0.1:{port}"), "=http"))
        }
        _ => Err("blocked"),
    }
}

fn parse(bytes: &[u8], key: &str, test: bool) -> Reply {
    let mut parts = bytes.rsplitn(2, |&b| b == b'\n');
    let code = parts.next().unwrap_or_default();
    let body = parts.next().unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let tokens = Tokens::deepseek(&json);
    let mut result = content(&json, code, key, test);
    let finish = &json["choices"][0]["finish_reason"];
    let partial =
        !test && (matches!(result, Err("incomplete")) || (result.is_ok() && finish != "stop"));
    if partial && let Ok(text) = &mut result {
        text.push_str(if finish == "length" {
            "（本次回答达到输出上限，内容可能不完整。）"
        } else {
            "（服务未确认回答是否完整。）"
        });
    }
    Reply {
        result,
        tokens,
        partial,
    }
}

// Search is a separate API billed by non-empty results, not by chat usage.
fn search_response(bytes: &[u8], key: &str) -> Reply {
    let mut parts = bytes.rsplitn(2, |&b| b == b'\n');
    let status = parts.next().unwrap_or_default();
    if let Err(code) = check_status(status) {
        return Reply::failed(code);
    }
    let Some(raw) = parts.next().and_then(|b| std::str::from_utf8(b).ok()) else {
        return Reply::failed("unknown");
    };
    if raw.contains(key) {
        return Reply::failed("unknown");
    }
    Reply {
        result: Ok(raw.to_owned()),
        tokens: None,
        partial: false,
    }
}

fn check_status(code: &[u8]) -> Result<(), &'static str> {
    match code {
        b"200" => Ok(()),
        b"401" | b"403" => Err("invalid"),
        b"402" => Err("balance"),
        b"429" => Err("rate_limit"),
        b"000" => Err("offline"),
        [b'3', _, _] => Err("blocked"),
        _ => Err("failed"),
    }
}
fn content(
    reply: &serde_json::Value,
    code: &[u8],
    key: &str,
    test: bool,
) -> Result<String, &'static str> {
    check_status(code)?;
    if test {
        return reply["data"]
            .as_array()
            .is_some_and(|list| list.iter().any(|m| m["id"] == super::MODEL))
            .then(String::new)
            .ok_or("failed");
    }
    let text = reply["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .trim();
    if text.contains(key) || credential::looks_like_key(text) {
        return Err("failed");
    }
    if text.is_empty()
        || reply.get("error").is_some()
        || reply["choices"][0]
            .get("finish_reason")
            .is_some_and(|v| !matches!(v.as_str(), Some("stop" | "length")))
    {
        return Err("incomplete");
    }
    Ok(text.chars().take(1000).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn missing_or_abnormal_completion_is_not_a_success() {
        let bytes = br#"{"choices":[{"message":{"content":"partial"}}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}
200"#;
        let reply = super::parse(bytes, "synthetic", false);
        assert!(reply.partial && reply.tokens.is_some());
        assert!(reply.result.unwrap().contains("未确认"));
        let aborted = br#"{"choices":[{"message":{"content":"partial"},"finish_reason":"aborted"}]}
200"#;
        let reply = super::parse(aborted, "synthetic", false);
        assert!(reply.partial && reply.result.is_err());
    }
    #[test]
    fn only_expected_success_body_can_be_displayed() {
        let parse = |bytes: &[u8], key: &str, test: bool| super::parse(bytes, key, test).result;
        let key = "sk-test-only-for-unit-tests";
        let bad = format!("{{\"choices\":[{{\"message\":{{\"content\":\"{key}\"}}}}]}}\n200");
        assert_eq!(parse(bad.as_bytes(), key, false), Err("failed"));
        assert_eq!(
            parse(b"secret reflected by server\n401", key, false),
            Err("invalid")
        );
        assert_eq!(parse(b"secret\n302", key, true), Err("blocked"));
        assert_eq!(parse(b"invalid\n200", key, true), Err("failed"));
        assert_eq!(
            parse(b"{\"data\":[{\"id\":\"deepseek-flash\"}]}\n200", key, true),
            Ok(String::new())
        );
        assert_eq!(
            parse(
                b"{\"choices\":[{\"message\":{\"content\":\"OK\"},\"finish_reason\":\"stop\"}]}\n200",
                key,
                false
            ),
            Ok("OK".into())
        );
    }
}
