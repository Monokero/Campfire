//! Scope-bound native pins owned by the daemon, independent of the interactive
//! checklist and the lifetime of any workbench window.
mod layout;
mod native;
mod paint;
mod store;
#[cfg(test)]
mod tests;

use crate::overlay::Mode;
pub use campfire_protocol::pins::{Side, Target};
use campfire_protocol::{
    Endpoint,
    pins::{self as wire, BAD_IMAGE, OFFLINE, Operation, Payload, Reply, Request, Style, rgba_len},
};
use std::{
    fs,
    io::{self, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use store::{Image, Store};

fn nonce() -> Result<String, &'static str> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| OFFLINE)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Clone)]
struct Shared {
    store: Arc<Mutex<Store>>,
    rendered: Arc<Condvar>,
    wake: SyncSender<()>,
    stopped: Arc<AtomicBool>,
}

impl Shared {
    fn notify(&self) {
        // One pending redraw is enough. The window thread reads the latest
        // state, never a backlog of stale pins or image frames.
        let _ = self.wake.try_send(());
    }

    fn apply(
        &self,
        scope: &str,
        op: Operation,
        anchor: Option<[i32; 2]>,
        image: Option<Image>,
    ) -> Result<(Reply, Vec<u8>), &'static str> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(OFFLINE);
        }
        let change = !matches!(op, Operation::List | Operation::Preview { .. });
        let result =
            self.store
                .lock()
                .map_err(|_| OFFLINE)?
                .apply(scope, op, anchor, image, Instant::now());
        if change && result.is_ok() {
            self.notify();
        }
        result
    }
}

#[derive(Clone)]
pub(crate) struct TrayControl(Shared);

impl TrayControl {
    pub(crate) fn hide_all(&self) {
        if let Ok(mut store) = self.0.store.lock() {
            store.hide_all();
        }
        self.0.notify();
    }
}

pub struct Pins {
    shared: Shared,
    path: PathBuf,
    port: u16,
    renderer: Option<thread::JoinHandle<()>>,
    pipe: Option<thread::JoinHandle<()>>,
}

impl Pins {
    pub(crate) fn start(mode: Mode, dir: &Path) -> Option<Self> {
        if mode == Mode::Preview
            || (mode == Mode::Game && std::env::var_os("CAMPFIRE_DATA_DIR").is_some())
        {
            return None;
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        let endpoint = Endpoint {
            token: nonce().ok()?,
            port,
        };
        let path = dir.join(wire::FILE);
        let (wake, rx) = mpsc::sync_channel(1);
        let shared = Shared {
            wake,
            rendered: Arc::new(Condvar::new()),
            store: Arc::new(Mutex::new(Store::default())),
            stopped: Arc::new(AtomicBool::new(false)),
        };
        let mut pins = Self {
            shared,
            path,
            port,
            renderer: None,
            pipe: None,
        };
        let worker = pins.shared.clone();
        let (ready, started) = mpsc::sync_channel(1);
        pins.renderer = Some(
            thread::Builder::new()
                .name("campfire-pins".into())
                .spawn(move || native::run(mode, worker, rx, ready))
                .ok()?,
        );
        started.recv_timeout(Duration::from_secs(2)).ok()?;
        let owner = pins.shared.clone();
        let token = endpoint.token.clone();
        pins.pipe = Some(
            thread::Builder::new()
                .name("campfire-pin-ipc".into())
                .spawn(move || {
                    while let Ok((mut stream, _)) = listener.accept() {
                        if owner.stopped.load(Ordering::Acquire) {
                            break;
                        }
                        let _ = serve(&mut stream, &token, &owner);
                    }
                })
                .ok()?,
        );
        fs::write(&pins.path, serde_json::to_vec(&endpoint).ok()?).ok()?;
        Some(pins)
    }

    pub(crate) fn tray(&self) -> TrayControl {
        TrayControl(self.shared.clone())
    }

    /// The shell computes this from *its* current session, profile and context.
    /// Neither an IPC client nor an earlier voice callback can change it.
    pub fn sync(&self, scope: &str) {
        if self.shared.store.lock().is_ok_and(|mut s| s.sync(scope)) {
            self.shared.notify();
        }
    }

    /// Four-second, game-only feedback for explicit actions while the workbench
    /// is closed. Never consumes a slot or becomes a voice "last pin" target.
    pub fn hint(&self, scope: &str, text: &str) -> Result<(), &'static str> {
        self.shared
            .store
            .lock()
            .map_err(|_| OFFLINE)?
            .hint(scope, text, Instant::now())?;
        self.shared.notify();
        Ok(())
    }

    pub fn tactic(&self, scope: &str, line: Option<&str>, until: Option<Instant>) {
        if let Ok(mut store) = self.shared.store.lock() {
            store.tactic(scope, line, until);
            self.shared.notify();
        }
    }

    pub fn tactic_visibility(&self, scope: &str) -> Option<wire::Visibility> {
        let store = self.shared.store.lock().ok()?;
        if !store.current(scope) {
            return None;
        }
        Some(store.tactic.as_ref()?.visibility)
    }

    // A short answer belongs to the current map, not the next encounter.
    // Explicit notes and pictures keep their own lifetime.
    pub fn dismiss_hint(&self) {
        if self
            .shared
            .store
            .lock()
            .is_ok_and(|mut s| s.notice.take().is_some())
        {
            self.shared.notify();
        }
    }

    // Unlike an ordinary toast, explicit equipment review needs a display
    // receipt before its three values can be reused by a later voice action.
    pub fn review(&self, scope: &str, text: &str) -> bool {
        let Ok(mut store) = self.shared.store.lock() else {
            return false;
        };
        if store.hint(scope, text, Instant::now()).is_err() {
            return false;
        }
        let Some(id) = store.notice.as_ref().map(|p| p.id) else {
            return false;
        };
        self.shared.notify();
        let result =
            self.shared
                .rendered
                .wait_timeout_while(store, Duration::from_millis(180), |s| {
                    s.notice
                        .as_ref()
                        .is_some_and(|p| p.id == id && p.visibility == wire::Visibility::Waiting)
                });
        result.is_ok_and(|(s, _)| {
            s.current(scope)
                && s.notice.as_ref().is_some_and(|p| {
                    p.id == id && p.visibility == wire::Visibility::Visible && !p.shortened
                })
        })
    }

    pub fn show_text(&self, scope: &str, text: &str, side: Side) -> Result<(), &'static str> {
        self.show(scope, Payload::Text { text: text.into() }, side)
    }

    pub fn stage_image(
        &self,
        scope: &str,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Result<String, &'static str> {
        let image = Image::from_rgba(width, height, rgba)?;
        match self
            .shared
            .apply(scope, Operation::Stage { width, height }, None, Some(image))?
            .0
        {
            Reply::Staged { image } => Ok(image),
            _ => Err(BAD_IMAGE),
        }
    }

    pub fn show_image(&self, scope: &str, image: &str, side: Side) -> Result<(), &'static str> {
        self.show(
            scope,
            Payload::Image {
                image: image.to_owned(),
            },
            side,
        )
    }

    fn show(&self, scope: &str, payload: Payload, side: Side) -> Result<(), &'static str> {
        let style = Style {
            side,
            ..Style::default()
        };
        self.place(scope, payload, style)
    }

    /// Use only for an explicitly chosen vertical position (top = 0).
    pub fn show_at(
        &self,
        scope: &str,
        payload: Payload,
        side: Side,
        y: u8,
    ) -> Result<(), &'static str> {
        self.place(
            scope,
            payload,
            Style {
                side,
                y,
                automatic: false,
                ..Style::default()
            },
        )
    }

    fn place(&self, scope: &str, payload: Payload, style: Style) -> Result<(), &'static str> {
        self.shared
            .apply(scope, Operation::Show { payload, style }, None, None)
            .map(|_| ())
    }

    pub fn close(&self, scope: &str, target: Target) -> Result<(), &'static str> {
        self.shared
            .apply(scope, Operation::Close { target }, None, None)
            .map(|_| ())
    }
}

impl Drop for Pins {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Release);
        self.sync("");
        self.shared.notify();
        let _ = fs::remove_file(&self.path);
        if self.pipe.is_some() {
            let addr = (Ipv4Addr::LOCALHOST, self.port).into();
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(200));
        }
        if let Some(worker) = self.renderer.take() {
            let _ = worker.join();
        }
        if let Some(worker) = self.pipe.take() {
            let _ = worker.join();
        }
    }
}

fn serve(stream: &mut TcpStream, token: &str, owner: &Shared) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    stream.set_nodelay(true)?;
    let until = Instant::now() + Duration::from_millis(500);
    let req: Request = wire::header(stream, until, wire::HEADER_LIMIT)?;
    if req.token != token {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut image = None;
    if let Operation::Stage { width, height } = req.op {
        // Confirm scope and bounds before an allocation or an upload.
        if !owner.store.lock().is_ok_and(|s| s.current(&req.scope)) {
            stream.write_all(&[0])?;
            return Ok(());
        }
        let len = rgba_len(width, height).ok_or(io::ErrorKind::InvalidData)?;
        stream.write_all(&[1])?;
        let mut rgba = vec![0; len];
        wire::read_exact(stream, &mut rgba, Instant::now() + Duration::from_secs(1))?;
        image = Some(Image::from_rgba(width, height, rgba).map_err(io::Error::other)?);
    }
    // Recheck after receiving bytes. A scope change while the socket was
    // open must not let late pixels or a queued command reach the new player.
    let (reply, bytes) = owner
        .apply(&req.scope, req.op, req.anchor, image)
        .unwrap_or_else(|message| {
            (
                Reply::Error {
                    message: message.into(),
                },
                Vec::new(),
            )
        });
    wire::packet(stream, &reply, wire::REPLY_LIMIT)?;
    stream.write_all(&bytes)
}
