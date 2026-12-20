//! Optional, explicitly selected Ollama chat. No game actions can originate here.
use campfire_protocol::Entry;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

static BUSY: AtomicBool = AtomicBool::new(false);

pub fn ask(model: &str, game: &str, history: &[Entry], deaths: usize) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    if BUSY.swap(true, Ordering::SeqCst) {
        let _ = tx.send("上一轮本机推理还没结束，稍后再试，或先用下方的提示按钮。".into());
        return rx;
    }
    let payload = payload(model, game, history, deaths);
    std::thread::spawn(move || {
        let response = run(&payload).unwrap_or_else(|| {
            "暂时没连上这个本机模型。检查 Ollama 和模型名，或切回本地引导。".to_owned()
        });
        BUSY.store(false, Ordering::SeqCst);
        let _ = tx.send(response);
    });
    rx
}
fn payload(model: &str, game: &str, history: &[Entry], deaths: usize) -> Value {
    let mut messages = vec![
        json!({"role":"system","content":format!("你是篝火，陪玩家玩{game}。同区最近8分钟记录了{deaths}次阵亡。你看不到游戏画面、角色或原始日志。中文简短回答，每轮给一个可验证的线索，问一个问题，等玩家作答。明确要答案时直说。缺证据就说明。不编造游戏数据，不声称已做任何操作。")}),
    ];
    for line in history
        .iter()
        .filter(|e| matches!(e.kind.as_str(), "coach" | "user"))
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        messages.push(
            json!({"role":if line.kind=="user"{"user"}else{"assistant"},"content":line.text}),
        );
    }
    json!({"model":model,"stream":false,"messages":messages,"options":{"num_predict":320}})
}
fn run(payload: &Value) -> Option<String> {
    #[cfg(windows)]
    let mut cmd = Command::new(
        std::path::Path::new(&std::env::var_os("SystemRoot")?).join("System32/curl.exe"),
    );
    #[cfg(not(windows))]
    let mut cmd = Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    // Fixed loopback endpoint. No shell, redirects, curlrc, proxy or user-controlled flags.
    let mut child = cmd
        .args([
            "-q",
            "--noproxy",
            "*",
            "--connect-timeout",
            "2",
            "--max-time",
            "45",
            "--max-filesize",
            "262144",
            "-fsS",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "http://127.0.0.1:11434/api/chat",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sent = child
        .stdin
        .take()?
        .write_all(payload.to_string().as_bytes());
    let out = child.wait_with_output().ok()?;
    if sent.is_err() || !out.status.success() {
        return None;
    }
    let reply: Value = serde_json::from_slice(&out.stdout).ok()?;
    let text = reply["message"]["content"].as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(1000).collect())
}

#[test]
fn prompt_uses_bounded_conversation_without_reminders() {
    let make = |kind: &str, text: &str| Entry {
        at: 0,
        kind: kind.into(),
        text: text.into(),
    };
    let mut history = vec![make("user", "记录"); 10];
    history.push(make("alert", "秘密便签"));
    history.push(make("evidence", "本地事件"));
    let p = payload("test", "PoE2", &history, 3);
    assert_eq!(p["messages"].as_array().unwrap().len(), 7);
    assert!(!p.to_string().contains("秘密便签"));
    assert!(!p.to_string().contains("本地事件"));
}
