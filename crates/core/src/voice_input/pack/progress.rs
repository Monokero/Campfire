//! The worker publishes one bounded sample; the existing voice status poll consumes it.
use super::{Result, TOTAL};
use campfire_protocol::voice_input::{
    InstallPart as Part, InstallProgress as Progress, InstallStage as Stage,
};
use std::{
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
pub const CANCELLED: &str = "安装已取消。已校验的完整下载可在重试时复用。";
const ACTIVE: u8 = 0;
const CANCELLING: u8 = 1;
const COMMITTING: u8 = 2;
pub struct Task {
    start: Instant,
    route: OnceLock<Result<super::proxy::Route>>,
    phase: AtomicU8,
    latest: Mutex<Progress>,
}
impl Task {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            route: OnceLock::new(),
            phase: AtomicU8::new(ACTIVE),
            latest: Mutex::new(Progress {
                stage: Stage::Connecting,
                part: Part::Runtime,
                attempt: 1,
                bytes: 0,
                total: TOTAL,
                percent: 0,
                retry_code: None,
                bps: None,
                eta_seconds: None,
            }),
        }
    }
    pub(super) fn route(&self) -> Result<&super::proxy::Route> {
        self.route
            .get_or_init(|| super::proxy::resolve(self))
            .as_ref()
            .map_err(|e| *e)
    }
    pub fn cancel(&self) {
        let _ =
            self.phase
                .compare_exchange(ACTIVE, CANCELLING, Ordering::AcqRel, Ordering::Acquire);
    }
    pub fn check(&self) -> Result<()> {
        if self.phase.load(Ordering::Acquire) == CANCELLING {
            return Err(CANCELLED);
        }
        if self.start.elapsed() >= Duration::from_secs(3600) {
            return Err("安装超过 60 分钟。可重试或使用离线包。 [V-TOTAL]");
        }
        Ok(())
    }
    pub fn commit(&self) -> Result<()> {
        self.check()?;
        self.phase
            .compare_exchange(ACTIVE, COMMITTING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| CANCELLED)?;
        self.update(Stage::Installing, Part::Pack, TOTAL, 1);
        Ok(())
    }
    pub fn snapshot(&self) -> Progress {
        let mut progress = self
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if self.phase.load(Ordering::Acquire) == CANCELLING {
            progress.stage = Stage::Cancelling;
            progress.bps = None;
            progress.eta_seconds = None;
        }
        progress
    }
    pub fn update(&self, stage: Stage, part: Part, bytes: u64, attempt: u8) {
        self.publish(stage, part, bytes, attempt, None, None);
    }
    pub fn retry(&self, part: Part, bytes: u64, attempt: u8, issue: &'static str) {
        self.update(Stage::Retry, part, bytes, attempt);
        let mut latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        latest.retry_code = issue
            .rsplit_once("[V-")
            .and_then(|(_, code)| code.strip_suffix(']'))
            .filter(|s| {
                s.len() <= 16
                    && s.bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            })
            .map(|s| format!("V-{s}"));
    }
    fn publish(
        &self,
        stage: Stage,
        part: Part,
        bytes: u64,
        attempt: u8,
        bps: Option<u64>,
        eta_seconds: Option<u64>,
    ) {
        let bytes = bytes.min(TOTAL);
        let mut latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        let retry_code = if attempt > 1 && latest.part == part {
            latest.retry_code.take()
        } else {
            None
        };
        *latest = Progress {
            stage,
            part,
            attempt,
            retry_code,
            bytes,
            total: TOTAL,
            percent: (100 * bytes / TOTAL).min(99) as u8,
            bps,
            eta_seconds,
        }
    }
}
/// Speed is the current attempt's rolling 5s average. Ignore connection
/// latency, short samples and highly uneven transfers when estimating ETA.
#[derive(Default)]
pub(super) struct Meter {
    samples: VecDeque<(u64, u64)>,
}
impl Meter {
    pub fn tick(&mut self, task: &Task, part: Part, offset: u64, attempt: u8, ms: u64, n: u64) {
        if self.samples.back().is_some_and(|last| n < last.1) {
            self.samples.clear()
        }
        if n == 0 {
            return;
        }
        self.samples.push_back((ms, n));
        while self
            .samples
            .front()
            .is_some_and(|s| ms.saturating_sub(s.0) > 5000)
        {
            self.samples.pop_front();
        }
        let (start, base) = self.samples[0];
        let elapsed = ms.saturating_sub(start);
        let bps = (elapsed >= 600).then(|| (n - base) * 1000 / elapsed);
        let eta = bps
            .filter(|speed| {
                if *speed == 0 || elapsed < 3500 || n - base < 64 * 1024 {
                    return false;
                }
                let (middle, bytes) = self.samples[self.samples.len() / 2];
                let a = (bytes - base) * 1000 / (middle - start).max(1);
                let b = (n - bytes) * 1000 / (ms - middle).max(1);
                a.min(b) > 0 && a.max(b) <= a.min(b) * 2
            })
            .and_then(|speed| {
                let seconds = TOTAL.saturating_sub(offset + n).div_ceil(speed);
                (seconds > 0 && seconds + task.start.elapsed().as_secs() < 3600).then_some(seconds)
            });
        task.publish(Stage::Downloading, part, offset + n, attempt, bps, eta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routing_is_lazy_and_failure_never_falls_back_to_direct() {
        let task = Task::new();
        assert!(task.route.get().is_none());
        assert!(task.route.set(Err("unresolved")).is_ok());
        for _ in 0..3 {
            assert_eq!(task.route().err(), Some("unresolved"));
        }
    }
    #[test]
    fn speed_resets_and_eta_requires_stable_samples() {
        let mut meter = Meter::default();
        let task = Task::new();
        let tick = |meter: &mut Meter, t, n| meter.tick(&task, Part::Model, 0, 1, t, n);
        for n in 0..=40 {
            tick(&mut meter, n * 100, 1 + n * 10000);
        }
        assert_eq!(task.snapshot().bps, Some(100000));
        assert!(task.snapshot().eta_seconds.is_some());
        for n in 41..=96 {
            tick(&mut meter, n * 100, 400001);
        }
        assert_eq!(task.snapshot().bps, Some(0));
        assert!(task.snapshot().eta_seconds.is_none());
        tick(&mut meter, 10000, 1);
        assert_eq!(task.snapshot().bps, None);
        task.commit().unwrap();
        task.cancel();
        assert_eq!(task.snapshot().stage, Stage::Installing);
        assert_eq!(task.snapshot().percent, 99);
    }
}
