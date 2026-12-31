//! Explicit cloud mode. No general history, files, game actions or user-supplied URL.
use crate::model::usage::{Answer, Outcome};
use campfire_protocol::credential::{self, Change, Info, Operation};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
mod context;
pub(crate) mod transport;
pub(crate) use context::Conversation;
use transport::Request;

pub const MODEL: &str = "deepseek-flash";

#[derive(Default)]
pub struct Cloud {
    file: Option<PathBuf>,
    saved: bool,
    pub enabled: bool,
    status: &'static str,
    test: Option<Request>,
    testing_saved: bool,
    active: Option<[u8; 32]>,
    chat: Option<Request>,
    context: bool,
    context_error: bool,
    pub dialogue: Conversation,
}

impl Cloud {
    pub fn attach(&mut self, dir: &Path) {
        let file = dir.join("deepseek.dpapi");
        self.saved = file.exists();
        self.file = Some(file);
        if let Some(path) = self.consent_file()
            && path.exists()
        {
            self.context = !path.with_extension("blocked").exists()
                && self.read().ok().is_some_and(|data| {
                    fs::metadata(&path).is_ok_and(|m| m.len() == 32)
                        && fs::read(&path).is_ok_and(|id| id == Sha256::digest(&data).as_slice())
                });
        }
        self.status = "idle";
    }
    // A separate opt-in for this exact DPAPI ciphertext. No key, history or
    // permission to enable a provider on the next launch is stored here.
    fn consent_file(&self) -> Option<PathBuf> {
        Some(
            self.file
                .as_ref()?
                .with_file_name("deepseek-context-v1.bin"),
        )
    }
    fn set_context(&mut self, on: bool) {
        self.context = false;
        self.context_error = false;
        let Some(path) = self.consent_file() else {
            return;
        };
        let blocked = path.with_extension("blocked");
        let remove = |file: &Path| match fs::remove_file(file) {
            Ok(()) => true,
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        if !on && !remove(&path) {
            self.context_error = true;
            let _ = fs::write(blocked, b"off");
            return;
        }
        if !remove(&blocked)
            || (on
                && !self
                    .active
                    .is_some_and(|binding| fs::write(&path, binding).is_ok()))
        {
            self.context_error = true;
            return;
        }
        self.context = on;
    }
    pub fn info(&self) -> Info {
        Info {
            saved: self.saved,
            enabled: self.enabled,
            status: self.status.into(),
            context: Some(self.context),
            context_save_error: self.context_error,
            context_turns: self.dialogue.len(),
            context_hint: if self.enabled && self.context {
                self.dialogue.label()
            } else {
                String::new()
            },
        }
    }
    pub fn thinking(&self) -> bool {
        self.chat.is_some()
    }
    pub fn cancel_chat(&mut self) -> bool {
        self.dialogue.cancel();
        self.chat.take().is_some()
    }
    pub fn clear_context(&mut self) {
        self.cancel_chat();
        self.dialogue = Conversation::default();
    }
    pub fn disable(&mut self) {
        self.enabled = false;
        self.active = None;
        self.clear_context();
        self.test = None;
        self.status = "idle";
    }
    fn read(&self) -> Result<Vec<u8>, &'static str> {
        let file = self.file.as_ref().ok_or("storage")?;
        if !self.saved || fs::metadata(file).map_err(|_| "storage")?.len() > 1024 {
            return Err("storage");
        }
        fs::read(file).map_err(|_| "storage")
    }
    pub fn binding(&self) -> Option<[u8; 32]> {
        self.active
    }
    #[cfg(windows)]
    pub(crate) fn advisor(&self, payload: String, search: bool) -> Result<Request, &'static str> {
        if !self.enabled || self.active.is_none() {
            return Err("blocked");
        }
        Request::send(self.load(&[])?, Some(payload), search)
    }
    #[cfg(windows)]
    pub(crate) fn advisor_failure(&mut self, status: &'static str) {
        if matches!(status, "invalid" | "balance" | "missing" | "storage") {
            self.disable();
            self.status = status;
        }
    }
    pub fn restore(&mut self, binding: [u8; 32]) -> bool {
        self.active = Some(binding);
        if self.load(&[]).is_err() {
            self.disable();
            self.status = "storage";
            return false;
        }
        self.enabled = true;
        true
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
        let data = self.read()?;
        if self
            .active
            .is_some_and(|binding| binding != <[u8; 32]>::from(Sha256::digest(&data)))
        {
            return Err("storage");
        }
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
        self.testing_saved =
            matches!(change.operation, Operation::Test) && change.sealed.is_empty();
        let context = matches!(
            change.operation,
            Operation::EnableContext | Operation::EnableAutoContext
        );
        let replace = self.saved && !change.sealed.is_empty();
        let preserve = context && !replace && (!self.enabled || !self.context);
        let public = preserve.then(|| std::mem::take(&mut self.dialogue));
        if !matches!(change.operation, Operation::Test) {
            // A failed replacement must never silently keep sending under the old key.
            self.disable();
            if matches!(change.operation, Operation::Delete) || replace {
                self.set_context(false);
            }
        }
        self.status = self.apply(change).unwrap_or_else(|status| status);
        if self.status == "saved" {
            self.set_context(context);
            if self.context
                && let Some(public) = public
            {
                self.dialogue = public;
            }
        }
        if self.testing_saved && matches!(self.status, "storage" | "missing") {
            let status = self.status;
            self.disable();
            self.status = status;
        }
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
            Operation::Enable
            | Operation::EnableAuto
            | Operation::EnableContext
            | Operation::EnableAutoContext => {
                self.load(&change.sealed)?;
                if !change.sealed.is_empty() {
                    self.store(&change.sealed)?;
                }
                self.active = Some(Sha256::digest(self.read()?).into());
                self.enabled = true;
                Ok("saved")
            }
            Operation::Test => {
                self.test = Some(Request::start(self.load(&change.sealed)?, None)?);
                Ok("testing")
            }
        }
    }
    pub fn ask(
        &mut self,
        input: &str,
        game: &str,
        area: Option<&str>,
        town: bool,
        deaths: usize,
        t: u64,
    ) {
        if self.context {
            self.dialogue.start(input, area, t);
        } else {
            self.dialogue.discard_guide();
        }
        self.chat = Some(
            match self.load(&[]).and_then(|key| {
                let payload = prompt(
                    input,
                    game,
                    area,
                    town,
                    deaths,
                    self.context.then_some(&self.dialogue),
                );
                Request::start(key, Some(payload))
            }) {
                Ok(job) => job,
                Err(status) => Request::failed(status),
            },
        );
    }
    pub fn poll(&mut self, t: u64) -> Option<Answer> {
        self.dialogue.expire(t);
        if let Some(result) = self.test.as_mut().and_then(Request::poll) {
            self.test = None;
            if self.testing_saved && matches!(result.result, Err("invalid" | "balance")) {
                self.disable();
            }
            self.status = match result.result {
                Ok(_) => "ok",
                Err(code) => code,
            };
        }
        let result = self.chat.as_mut()?.poll()?;
        self.chat = None;
        let outcome = if result.partial {
            Outcome::Incomplete
        } else if result.result.is_ok() {
            Outcome::Success
        } else {
            Outcome::Failed
        };
        let text = match result.result {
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
                    "incomplete" => "没有收到完整的回答。",
                    _ => "暂时无法回答，请稍后再试。",
                };
                format!("DeepSeek {reason}已切回本地引导，可在模型设置中重新启用。")
            }
        };
        if matches!(outcome, Outcome::Success) {
            self.dialogue.complete(&text, t);
        } else {
            self.dialogue.cancel();
        }
        Some(Answer::new(text, outcome, result.tokens))
    }
}

// An allowlist of arguments, deliberately no Session, Snapshot, Entry or log line.
fn prompt(
    input: &str,
    game: &str,
    area: Option<&str>,
    town: bool,
    deaths: usize,
    dialogue: Option<&Conversation>,
) -> String {
    let area = match (area, town) {
        (Some(area), true) if dialogue.is_some() => {
            format!("当前在城镇「{area}」，阵亡次数指回城前的区域。")
        }
        (Some(area), false) => format!("当前地图是{area}。"),
        _ => String::new(),
    };
    let system = format!(
        "你是篝火，陪玩家玩{game}。{area}同区最近8分钟记录了{deaths}次阵亡。用简短中文回答，默认先给一条可验证的线索，需要时问一个问题，明确要答案时直说。你看不到画面、角色、背包和日志，不知道的就说明，不声称已操作游戏。"
    );
    let messages = match dialogue {
        Some(d) => d.messages(system, input),
        None => vec![
            serde_json::json!({"role":"system","content":system}),
            serde_json::json!({"role":"user","content":input}),
        ],
    };
    serde_json::json!({
        "model": MODEL, "thinking": {"type":"disabled"}, "stream":false, "max_tokens":320,
        "messages":messages
    })
    .to_string()
}

#[cfg(test)]
mod tests;
