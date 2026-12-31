//! Decode off the core thread. The device itself stays on the controller
//! thread so that a synchronous model call can never delay closing the mic.
use super::{
    gate::{Audio, Event, Gate},
    sense::Sense,
};
use campfire_protocol::voice_input::Wake;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};

pub enum Update {
    Loaded,
    Failed(&'static str),
    Voice(u64, Event),
}
static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
struct Lease;
impl Drop for Lease {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release)
    }
}
pub struct Worker {
    epoch: Arc<AtomicU64>,
    submit: SyncSender<(u64, Audio)>,
    pub results: Receiver<Update>,
}
impl Worker {
    #[cfg(test)]
    pub fn active() -> bool {
        ACTIVE.load(Ordering::Acquire)
    }
    #[cfg(test)]
    pub fn standin() -> (Self, SyncSender<Update>) {
        let (submit, _) = mpsc::sync_channel(1);
        let (tx, results) = mpsc::sync_channel(4);
        (
            Self {
                epoch: Arc::new(AtomicU64::new(1)),
                submit,
                results,
            },
            tx,
        )
    }
    pub fn start(root: PathBuf, wake: Wake) -> Result<Self, &'static str> {
        if ACTIVE.swap(true, Ordering::AcqRel) {
            return Err("上次语音正在关闭，请稍后再开启。");
        }
        let lease = Lease;
        let (submit, frames) = mpsc::sync_channel::<(u64, Audio)>(90);
        let (tx, results) = mpsc::sync_channel(8);
        let epoch = Arc::new(AtomicU64::new(1));
        let current = epoch.clone();
        thread::Builder::new()
            .name("campfire-voice".into())
            .spawn(move || {
                let _lease = lease;
                let recognizer = match Sense::open(&root) {
                    Ok(r) => r,
                    Err(err) => {
                        let _ = tx.send(Update::Failed(err));
                        return;
                    }
                };
                if tx.send(Update::Loaded).is_err() {
                    return;
                }
                let mut gate = Gate::new(wake);
                let mut id = 1;
                loop {
                    if current.load(Ordering::Acquire) != id {
                        id = current.load(Ordering::Acquire);
                        gate = Gate::new(wake);
                    }
                    let (stamp, samples) = match frames.recv_timeout(Duration::from_millis(100)) {
                        Ok(f) => f,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(_) => break,
                    };
                    if current.load(Ordering::Acquire) != stamp {
                        continue;
                    }
                    if stamp != id {
                        gate = Gate::new(wake);
                        id = stamp
                    }
                    match gate.push(&samples, |pcm| recognizer.recognize(pcm)) {
                        Ok(Some(event)) => {
                            if tx.send(Update::Voice(id, event)).is_err() {
                                break;
                            }
                        }
                        Ok(None) => (),
                        Err(err) => {
                            let _ = tx.send(Update::Failed(err));
                            break;
                        }
                    }
                }
            })
            .map_err(|_| "无法启动语音工作线程。")?;
        Ok(Self {
            epoch,
            submit,
            results,
        })
    }
    pub fn accept(&self, frame: Audio) -> bool {
        self.submit.try_send((self.generation(), frame)).is_ok()
    }
    pub fn generation(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }
    pub fn invalidate(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.invalidate()
    }
}
