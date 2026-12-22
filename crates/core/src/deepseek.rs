//! Explicit cloud mode. No general history, files, game actions or user-supplied URL.
use campfire_protocol::credential::{self, Change, Info, Operation};
use std::{
    fs,
    path::{Path, PathBuf},
};
mod transport;
use transport::Request;

pub const MODEL: &str = "deepseek-flash";

#[derive(Default)]
pub struct Cloud {
    file: Option<PathBuf>,
    saved: bool,
    pub enabled: bool,
    status: &'static str,
    test: Option<Request>,
    chat: Option<Request>,
}

impl Cloud {
    pub fn attach(&mut self, dir: &Path) {
        let file = dir.join("deepseek.dpapi");
        self.saved = file.exists();
        self.file = Some(file);
        self.status = "idle";
    }
    pub fn info(&self) -> Info {
        Info {
            saved: self.saved,
            enabled: self.enabled,
            status: self.status.into(),
        }
    }
    pub fn thinking(&self) -> bool {
        self.chat.is_some()
    }
    pub fn cancel_chat(&mut self) -> bool {
        self.chat.take().is_some()
    }
    pub fn disable(&mut self) {
        self.enabled = false;
        self.cancel_chat();
        self.test = None;
        self.status = "idle";
    }
    fn load(&self, sealed: &[u8]) -> Result<String, &'static str> {
        let file = self.file.as_deref().ok_or("storage")?;
        let dir = file.parent().ok_or("storage")?;
        if !sealed.is_empty() {
            return credential::open(sealed, dir).ok_or("storage");
        }
        if !self.saved {
            return Err("missing");
        }
        let data = fs::read(file).map_err(|_| "storage")?;
        credential::open(&data, dir).ok_or("storage")
    }
    fn store(&mut self, blob: &[u8]) -> Result<(), &'static str> {
        let file = self.file.as_deref().ok_or("storage")?;
        let tmp = file.with_extension("dpapi.tmp");
        let result = fs::write(&tmp, blob).and_then(|_| fs::rename(&tmp, file));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
            return Err("storage");
        }
        self.saved = true;
        Ok(())
    }
    pub fn configure(&mut self, change: Change) {
        self.test = None;
        self.cancel_chat();
        if !matches!(change.operation, Operation::Test) {
            // A failed replacement must never silently keep sending under the old key.
            self.disable();
        }
        self.status = self.apply(change).unwrap_or_else(|status| status);
    }
    fn apply(&mut self, change: Change) -> Result<&'static str, &'static str> {
        match change.operation {
            Operation::Delete => {
                let file = self.file.as_deref().ok_or("storage")?;
                if let Err(e) = fs::remove_file(file)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    return Err("storage");
                }
                self.saved = false;
                Ok("removed")
            }
            Operation::Enable => {
                self.load(&change.sealed)?;
                if !change.sealed.is_empty() {
                    self.store(&change.sealed)?;
                }
                self.enabled = true;
                Ok("saved")
            }
            Operation::Test => {
                self.test = Some(Request::start(self.load(&change.sealed)?, None)?);
                Ok("testing")
            }
        }
    }
    pub fn ask(&mut self, input: &str, game: &str, area: Option<&str>, deaths: usize) {
        self.chat = Some(
            match self.load(&[]).and_then(|key| {
                let payload = prompt(input, game, area, deaths);
                Request::start(key, Some(payload))
            }) {
                Ok(job) => job,
                Err(status) => Request::failed(status),
            },
        );
    }
    pub fn poll(&mut self) -> Option<String> {
        if let Some(result) = self.test.as_mut().and_then(Request::poll) {
            self.test = None;
            self.status = match result {
                Ok(_) => "ok",
                Err(code) => code,
            };
        }
        let result = self.chat.as_mut()?.poll()?;
        self.chat = None;
        Some(match result {
            Ok(text) => text,
            Err(code) => {
                self.disable();
                self.status = code;
                let reason = match code {
                    "invalid" => "密钥被拒绝，请检查密钥。",
                    "balance" => "余额不足，请检查账户余额。",
                    "rate_limit" => "请求频繁，请稍后再试。",
                    "timeout" => "响应超时。",
                    "storage" => "无法读取密钥，请重新保存。",
                    "offline" => "连接失败，请检查网络。",
                    "blocked" => "未能确认安全连接。",
                    _ => "暂时无法回答，请稍后再试。",
                };
                format!("DeepSeek {reason}已切回本地引导，可在模型设置中重新启用。")
            }
        })
    }
}

// An allowlist of arguments, deliberately no Session, Snapshot, Entry or log line.
fn prompt(input: &str, game: &str, area: Option<&str>, deaths: usize) -> String {
    let area = area.map(|a| format!("当前地图是{a}。")).unwrap_or_default();
    serde_json::json!({
        "model": MODEL, "thinking": {"type":"disabled"}, "stream":false, "max_tokens":320,
        "messages":[
            {"role":"system","content":format!("你是篝火，陪玩家玩{game}。{area}同区最近8分钟记录了{deaths}次阵亡。用简短中文回答，默认先给一条可验证的线索，需要时问一个问题，明确要答案时直说。你看不到画面、角色、背包和日志，不知道的就说明，不声称已操作游戏。")},
            {"role":"user","content":input}
        ]
    }).to_string()
}

#[cfg(test)]
mod tests;
