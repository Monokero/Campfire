use super::{
    badge::Badge,
    gate::{Event, Turn},
    mic, pack,
    worker::{Update, Worker},
};
use campfire_protocol::voice_input::{Control, LocalAction, Phase, Status, Wake};
use std::{
    sync::Arc,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const CLOSED: &str = "语音输入已关闭。";
const BLOCKED: &str = "演示与隔离模式不启用麦克风。";
const DISPLAY: &str = "无法显示收音提示，语音输入已关闭。";
const PAUSED: &str = "等待游戏回到前台，当前未收音。";
const CHANGED: &str = "当前会话已变，请重新打开语音面板。";
const READY: &str = "请打开篝火核对口述草稿，收音已暂停。";
const INSTALL_START_FAILED: &str = "无法启动语音包下载。 [V-START]";
const MAX_DRAFT: Duration = Duration::from_secs(120);

struct Download {
    task: Arc<pack::Task>,
    done: Receiver<Result<(), &'static str>>,
    prior: Option<pack::Stamp>,
}
struct Recovery {
    seen: Option<pack::Stamp>,
    checked: Option<Receiver<Result<(), &'static str>>>,
    invalid: bool,
}

pub struct Controller {
    allowed: bool,
    scope: String,
    wake: Wake,
    commands: bool,
    phase: Phase,
    hint: &'static str,
    notice: Option<(Instant, &'static str)>,
    installing: Option<Download>,
    recovery: Option<Recovery>,
    worker: Option<Worker>,
    device: Option<mic::Device>,
    badge: Option<Badge>,
    serial: u64,
    pending: Option<(Instant, Turn)>,
}

impl Controller {
    pub fn new(allowed: bool) -> Self {
        Self {
            allowed,
            scope: String::new(),
            wake: Wake::Campfire,
            commands: false,
            phase: Phase::Off,
            hint: CLOSED,
            notice: None,
            installing: None,
            recovery: None,
            worker: None,
            device: None,
            badge: None,
            pending: None,
            serial: 0,
        }
    }
    fn phase(&mut self, p: Phase, h: &'static str) {
        self.phase = p;
        self.hint = h;
    }
    fn invalidate(&mut self) {
        self.device = None;
        if let Some(w) = &self.worker {
            w.invalidate()
        }
    }
    fn off(&mut self, h: &'static str) {
        self.recovery = None;
        self.invalidate();
        self.worker = None;
        self.pending = None;
        self.commands = false;
        self.notice = None;
        self.badge = None;
        self.phase(Phase::Off, h);
    }
    fn fail(&mut self, h: &'static str) {
        self.off(h);
        self.phase = Phase::Error;
    }
    fn status(&self, review: bool) -> Status {
        let data = self.pending.as_ref().filter(|_| review).map(|(_, t)| t);
        Status {
            progress: self.installing.as_ref().map(|job| job.task.snapshot()),
            // The same integrity check also runs on microphone startup.
            install_failed: self.phase == Phase::Error
                && (self.recovery.as_ref().is_some_and(|r| !r.invalid)
                    || self.hint == INSTALL_START_FAILED),
            enabled: self.worker.is_some(),
            installed: !self
                .recovery
                .as_ref()
                .is_some_and(|r| r.checked.is_some() || r.invalid)
                && pack::available().is_some(),
            phase: self.phase,
            hint: self.hint.to_owned(),
            wake: self.wake,
            commands: self.commands,
            id: if self.pending.is_some() {
                self.serial
            } else {
                0
            },
            draft: data.map(|t| t.text.clone()),
            intent: data.and_then(|t| t.action.clone()),
        }
    }
    fn error(&self, why: &str) -> Status {
        Status {
            hint: why.into(),
            install_failed: false,
            phase: Phase::Error,
            ..self.status(false)
        }
    }
    pub fn stop(&mut self) {
        if self.installing.is_none() {
            self.off(CLOSED)
        }
    }
    fn begin(
        &mut self,
        install: impl FnOnce(&pack::Task) -> Result<(), &'static str> + Send + 'static,
    ) {
        let prior = pack::available().and_then(|p| pack::Stamp::at(&p));
        let (tx, done) = mpsc::channel();
        let task = Arc::new(pack::Task::new());
        let worker = Arc::clone(&task);
        self.recovery = None;
        if thread::Builder::new()
            .name("campfire-voice-pack".into())
            .spawn(move || {
                let _ = tx.send(install(&worker));
            })
            .is_err()
        {
            self.fail(INSTALL_START_FAILED);
        } else {
            self.installing = Some(Download { task, done, prior });
            self.phase(
                Phase::Installing,
                "正在安装离线语音包，完成后不会自动开麦。",
            );
        }
    }
    // Only look for a replacement after an installation error. Do not poll
    // or load a model in the idle loop. Verify each changed set once.
    fn check_recovery(&mut self) {
        let Some(recovery) = self.recovery.as_mut() else {
            return;
        };
        let path = pack::available();
        let stamp = path.as_deref().and_then(pack::Stamp::at);
        if let Some(rx) = &recovery.checked {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Ok(())) if stamp == recovery.seen && stamp.is_some() => {
                    self.off("已校验离线语音包，可以手动开启语音。");
                    return;
                }
                Ok(Err(msg)) if stamp == recovery.seen => {
                    self.hint = msg;
                    recovery.invalid = true;
                    recovery.checked = None;
                }
                _ => recovery.checked = None,
            }
        }
        if stamp == recovery.seen {
            return;
        }
        recovery.seen = stamp;
        if let Some(path) = path {
            let (tx, rx) = mpsc::channel();
            if thread::Builder::new()
                .name("campfire-voice-verify".into())
                .spawn(move || {
                    let _ = tx.send(pack::verify(&path));
                })
                .is_ok()
            {
                recovery.checked = Some(rx)
            }
        }
    }
    pub fn request(&mut self, scope: &str, control: Control) -> Status {
        if matches!(control, Control::Stop) {
            self.stop();
            return self.status(false);
        }
        if scope != self.scope || scope.is_empty() {
            return self.error(CHANGED);
        }
        self.expire();
        let mut review = false;
        match control {
            Control::Status | Control::Review => {
                self.check_recovery();
                review = matches!(control, Control::Review);
            }
            Control::Stop => (),
            Control::CancelInstall => {
                if let Some(job) = &self.installing {
                    job.task.cancel()
                }
            }
            Control::Revise { id, text } => {
                if id != self.serial || self.pending.is_none() {
                    return self.error("草稿已过期，请重新唤醒。");
                }
                if text.chars().count() > 300
                    || text.chars().any(char::is_control)
                    || campfire_protocol::credential::looks_like_key(&text)
                {
                    return self.error("草稿过长或包含敏感信息。");
                }
                // Re-evaluate an edited local draft without rearming a direct
                // command, extending its lifetime or calling the router.
                if let Some((_, turn)) = self.pending.as_mut() {
                    turn.action = super::gate::revised_command(&text, self.wake);
                    turn.text = text;
                    turn.direct = false;
                }
                review = true;
            }
            Control::Discard { id } => {
                if id != self.serial || self.pending.take().is_none() {
                    return self.error("草稿已过期，请重新唤醒。");
                }
                self.phase(Phase::Paused, PAUSED);
            }
            Control::Start { wake, commands } => {
                if !self.allowed {
                    return self.error(BLOCKED);
                }
                if self.installing.is_some() || self.worker.is_some() {
                    return self.status(false);
                }
                self.off(CLOSED);
                self.wake = wake;
                let Some(root) = pack::available() else {
                    return self.error(pack::MISSING);
                };
                match Worker::start(root, wake) {
                    Ok(worker) => {
                        self.worker = Some(worker);
                        self.commands = commands;
                        self.phase(Phase::Loading, "正在校验并加载本地语音包，尚未收音。");
                    }
                    Err(h) => self.fail(h),
                }
            }
            Control::Install => {
                if !self.allowed {
                    return self.error(BLOCKED);
                }
                if self.installing.is_some() || self.worker.is_some() {
                    return self.status(false);
                }
                self.begin(pack::install);
            }
        }
        self.status(review)
    }

    pub fn wants_game(&self) -> bool {
        self.worker.is_some()
    }

    fn expire(&mut self) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed() >= MAX_DRAFT)
        {
            self.pending = None;
            self.phase(Phase::Paused, PAUSED)
        }
        if self
            .notice
            .is_some_and(|(t, _)| t.elapsed() > Duration::from_secs(4))
        {
            self.notice = None
        }
    }
    fn process(&mut self, event: Event, route: &mut impl FnMut(LocalAction) -> bool) {
        match event {
            Event::Waiting => self.phase(Phase::Waiting, "等待唤醒。"),
            Event::Awake => {
                self.notice = None;
                self.phase(Phase::Listening, "已唤醒，请说一句。")
            }
            Event::Hint(h) => {
                self.phase(Phase::Waiting, "等待唤醒。");
                self.notice = Some((Instant::now(), h))
            }
            Event::Review(turn) => {
                if self.commands
                    && turn.direct
                    && let Some(action) = turn.action.clone()
                    && let Some(hint) = super::gate::direct_hint(&action)
                    && route(action)
                {
                    self.notice = Some((Instant::now(), hint));
                    self.phase(Phase::Waiting, "等待唤醒。");
                    return;
                }
                self.invalidate();
                self.serial = self.serial.wrapping_add(1).max(1);
                self.pending = Some((Instant::now(), turn));
                self.notice = None;
                self.phase(Phase::Ready, READY);
            }
        }
    }

    pub fn tick(
        &mut self,
        scope: &str,
        foreground: bool,
        muted: bool,
        mut route: impl FnMut(LocalAction) -> bool,
    ) {
        if self.scope != scope {
            if self.worker.is_some() {
                self.off("会话已更换，请重新开启语音。")
            }
            self.scope = scope.to_owned();
        }
        if let Some(job) = &self.installing {
            let result = match job.done.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("语音包安装中断，请重试。"),
                Ok(r) => r,
            };
            let prior = self.installing.take().unwrap().prior;
            match result {
                Ok(()) => self.off("安装完成 · 100%，可以手动开启语音。"),
                Err(pack::CANCELLED) => self.off(pack::CANCELLED),
                Err(e) => {
                    self.fail(e);
                    self.recovery = Some(Recovery {
                        seen: prior,
                        checked: None,
                        invalid: false,
                    });
                }
            }
        }
        if self.worker.is_none() {
            return;
        }
        if muted || !self.allowed {
            self.off("静音已关闭语音输入，请解除静音后手动开启。");
            return;
        }
        self.expire();
        if !foreground && self.device.is_some() {
            self.invalidate();
            self.notice = None;
            self.phase(Phase::Paused, PAUSED)
        }
        loop {
            let worker = self.worker.as_ref().expect("worker exists");
            match worker.results.try_recv() {
                Ok(Update::Loaded) => self.phase(Phase::Paused, PAUSED),
                Ok(Update::Voice(id, event)) => {
                    if foreground && self.device.is_some() && id == worker.generation() {
                        self.process(event, &mut route);
                    }
                }
                Ok(Update::Failed(reason)) => {
                    self.fail(reason);
                    return;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.fail("语音识别已中断，请重新开启。");
                    return;
                }
            }
        }
        if !foreground {
            if let Some(badge) = self.badge.as_mut() {
                badge.show(String::new());
            }
            return;
        }
        if !cfg!(test) {
            if self.badge.is_none() {
                self.badge = Badge::start()
            }
            if self.badge.is_none() {
                self.fail(DISPLAY);
                return;
            }
        }
        if self.phase == Phase::Paused {
            match mic::Device::open() {
                Ok(device) => {
                    self.device = Some(device);
                    self.phase(Phase::Waiting, "等待唤醒。")
                }
                Err(reason) => {
                    self.fail(reason);
                    return;
                }
            }
        }
        let label = match self.phase {
            Phase::Waiting => format!("●  待唤醒  ·  说「{}」", self.wake.phrase()),
            Phase::Listening => "●  正在收音  ·  请说一句".into(),
            Phase::Ready => "口述待核对  ·  打开篝火查看".into(),
            _ => "语音加载中  ·  未收音".into(),
        };
        let badge = if let Some((_, note)) = self.notice {
            format!("●  {note}  ·  待唤醒")
        } else {
            label
        };
        if self.badge.as_mut().is_some_and(|b| !b.show(badge)) {
            self.fail(DISPLAY);
            return;
        }
        if let (Some(device), Some(worker)) = (&mut self.device, &self.worker) {
            for _ in 0..32 {
                match device.read() {
                    Ok(Some(frame)) if worker.accept(frame) => (),
                    Ok(Some(_)) => {
                        self.fail("语音处理繁忙，已停止收音，请稍后重新开启。");
                        return;
                    }
                    Ok(None) => break,
                    Err(h) => {
                        self.fail(h);
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod integration;
#[cfg(test)]
mod tests;
