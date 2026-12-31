//! Character-scoped route notebook and opt-in PoB2 sandbox. Profile identity
//! and verified level only come from the daemon; IPC cannot set either one.
mod candidate;
mod host;
mod import;
mod plans;
mod process;
mod question;
mod runtime;
mod storage;
#[cfg(test)]
mod tests;
mod worker;
mod xml;

use campfire_protocol::{
    Endpoint,
    builds::{
        ENDPOINT, OFFLINE, Operation, PACKET_LIMIT, Progress, RESPONSE_LIMIT, Reply, Report,
        Request, STALE, Source, State, Summary, VERSION,
    },
    pins::{header, packet, valid_scope},
};
use import::{MISSING, Snapshot};
use plans::Book;
use std::{
    fs, io,
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use storage::{CORRUPT, Owner, UNKNOWN};
pub use worker::worker;

type Result<T> = std::result::Result<T, &'static str>;
const CANCELLED: &str = "已取消。";
const BUSY: &str = "正在处理上一项任务，请稍后再试。";
const TTL: Duration = Duration::from_secs(15 * 60);
type Outcome = std::result::Result<Option<Report>, String>;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_id() -> Result<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| OFFLINE)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Clone)]
struct Task {
    progress: Arc<Mutex<Progress>>,
    cancelled: Arc<AtomicBool>,
}

impl Task {
    fn new(name: &str) -> Result<Self> {
        Ok(Self {
            progress: Arc::new(Mutex::new(Progress {
                id: new_id()?,
                task: name.into(),
                phase: "正在准备".into(),
                percent: None,
            })),
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }
    fn update(&self, phase: &str, percent: Option<u8>) {
        if let Ok(mut p) = self.progress.lock() {
            p.phase = phase.into();
            p.percent = percent;
        }
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release)
    }
    fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(CANCELLED)
        } else {
            Ok(())
        }
    }
}

struct Job {
    task: Task,
    handle: thread::JoinHandle<Outcome>,
    calculation: bool,
}

struct Held {
    snapshot: Snapshot,
    expires: Option<Instant>,
}

impl Held {
    fn new(snapshot: Snapshot, now: Instant) -> Self {
        let expires = (!snapshot.info.remembered).then_some(now + TTL);
        Self { snapshot, expires }
    }
    fn summary(&self, now: Instant) -> Summary {
        let mut info = self.snapshot.info.clone();
        info.left = self
            .expires
            .map(|t| t.saturating_duration_since(now).as_secs().max(1) as u32);
        info
    }
}

struct Store {
    dir: PathBuf,
    scope: String,
    owner: Option<Owner>,
    level: Option<u8>,
    book: Book,
    current: Option<Held>,
    target: Option<Held>,
    storage_error: bool,
    installed: bool,
    job: Option<Job>,
    report: Option<Report>,
    problem: Option<String>,
    question: Option<question::Ticket>,
}

impl Store {
    fn new(dir: &Path) -> Self {
        Self {
            dir: dir.into(),
            scope: String::new(),
            owner: None,
            level: None,
            book: Book::default(),
            current: None,
            target: None,
            storage_error: false,
            installed: runtime::installed(dir),
            job: None,
            report: None,
            problem: None,
            question: None,
        }
    }

    fn side(&mut self, source: Source) -> &mut Option<Held> {
        match source {
            Source::Current => &mut self.current,
            Source::Target => &mut self.target,
        }
    }

    fn invalidate(&mut self, all: bool) {
        self.question = None;
        if let Some(job) = &self.job
            && (all || job.calculation)
        {
            job.task.cancel();
        }
        self.report = None;
        self.problem = None;
    }

    fn restore(&mut self) -> Result<()> {
        let Some(owner) = &self.owner else {
            return Ok(());
        };
        let book = owner.load(&self.dir)?;
        let read = |text: &Option<String>| -> Result<Option<Held>> {
            text.as_deref()
                .map(|xml| Snapshot::parse(xml, true).map(|s| Held::new(s, Instant::now())))
                .transpose()
        };
        let current = read(&book.current)?;
        let target = read(&book.target)?;
        self.book = book;
        self.current = current;
        self.target = target;
        Ok(())
    }

    fn sync(&mut self, scope: &str, identity: Option<Owner>, level: Option<u8>) {
        if self.scope != scope || self.owner != identity {
            self.invalidate(true);
            self.scope = scope.into();
            self.owner = identity;
            self.current = None;
            self.target = None;
            self.book = Book::default();
            self.storage_error = self.restore().is_err();
        }
        let level = level.filter(|l| self.owner.is_some() && plans::valid_level(*l));
        if self.level != level {
            self.question = None;
        }
        self.level = level;
        self.tick(Instant::now());
    }

    fn forget(&mut self, id: &Owner) -> Result<()> {
        if self.owner.as_ref() == Some(id) {
            self.sync("", None, None);
        }
        id.forget(&self.dir)
    }

    fn tick(&mut self, now: Instant) {
        if self
            .question
            .as_ref()
            .is_some_and(|ticket| ticket.expired(now))
        {
            self.question = None;
        }
        for side in [Source::Current, Source::Target] {
            if self
                .side(side)
                .as_ref()
                .and_then(|x| x.expires)
                .is_some_and(|until| now >= until)
            {
                *self.side(side) = None;
                self.invalidate(false);
            }
        }
        if self.job.as_ref().is_some_and(|j| j.handle.is_finished())
            && let Some(job) = self.job.take()
        {
            let result = job
                .handle
                .join()
                .unwrap_or_else(|_| Err("任务意外结束，请重试。".into()));
            self.installed = runtime::installed(&self.dir);
            if job.task.check().is_ok() {
                match result {
                    Ok(report) => self.report = report,
                    Err(error) => self.problem = Some(error),
                }
            }
        }
    }

    fn state(&self) -> State {
        let now = Instant::now();
        let job = self
            .job
            .as_ref()
            .and_then(|j| j.task.progress.lock().ok().map(|p| p.clone()));
        State {
            verified: self.owner.is_some(),
            level: self.level,
            manual_level: self.book.manual_level,
            plans: self.book.plans.clone(),
            active: self.book.active.clone(),
            next: self.book.next(self.level),
            current: self.current.as_ref().map(|c| c.summary(now)),
            target: self.target.as_ref().map(|t| t.summary(now)),
            storage_error: self.storage_error,
            installed: self.installed,
            offline_package: runtime::offline(&self.dir),
            job,
            report: self.report.clone(),
            problem: self.problem.clone(),
            ticket: None,
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut Book) -> Result<()>) -> Result<()> {
        if self.storage_error {
            return Err(CORRUPT);
        }
        let owner = self.owner.as_ref().ok_or(UNKNOWN)?;
        let mut draft = self.book.clone();
        change(&mut draft)?;
        draft.check()?;
        owner.save(&self.dir, &draft)?;
        self.book = draft;
        Ok(())
    }

    fn start(
        &mut self,
        calculation: bool,
        f: impl FnOnce(Task, PathBuf) -> Outcome + Send + 'static,
    ) -> Result<()> {
        if self.job.is_some() {
            return Err(BUSY);
        }
        let task = Task::new(if calculation { "run" } else { "install" })?;
        let callback = task.clone();
        let dir = self.dir.clone();
        let handle = thread::Builder::new()
            .name("campfire-builds-job".into())
            .spawn(move || f(callback, dir))
            .map_err(|_| OFFLINE)?;
        self.report = None;
        self.problem = None;
        self.job = Some(Job {
            task,
            handle,
            calculation,
        });
        Ok(())
    }

    fn apply(&mut self, scope: &str, op: Operation) -> Result<State> {
        if !valid_scope(scope) || self.scope != scope {
            return Err(STALE);
        }
        let now = Instant::now();
        self.tick(now);
        if !matches!(op, Operation::Status | Operation::Next) {
            self.question = None;
        }
        match op {
            Operation::Question { kind } => {
                let ticket = question::Ticket::issue(self, kind, now)?;
                let mut response = self.state();
                response.ticket = Some(ticket.id.clone());
                self.question = Some(ticket);
                return Ok(response);
            }
            Operation::Status | Operation::Next => (),
            Operation::Save { plan } => self.edit(|b| b.save(plan))?,
            Operation::Select { id } => self.edit(|b| b.select(id))?,
            Operation::Delete { id } => self.edit(|b| b.delete(id))?,
            Operation::Progress { id, done } => self.edit(|b| b.progress(id, done))?,
            Operation::Level { level } => self.edit(|b| {
                b.manual_level = level;
                Ok(())
            })?,
            Operation::Purge => {
                self.owner.as_ref().ok_or(UNKNOWN)?.forget(&self.dir)?;
                self.invalidate(false);
                self.book = Book::default();
                self.current = None;
                self.target = None;
                self.storage_error = false;
            }
            Operation::Import {
                source,
                text,
                remember,
            } => {
                if remember && self.owner.is_none() {
                    return Err(UNKNOWN);
                }
                let fresh = Snapshot::parse(&text, remember)?;
                if remember || self.book.snapshot(source).is_some() {
                    self.edit(|b| {
                        *b.snapshot(source) = remember.then(|| fresh.xml.clone());
                        Ok(())
                    })?;
                }
                self.invalidate(false);
                *self.side(source) = Some(Held::new(fresh, now));
            }
            Operation::Discard { source } => {
                if self.book.snapshot(source).is_some() {
                    self.edit(|b| {
                        *b.snapshot(source) = None;
                        Ok(())
                    })?;
                }
                self.invalidate(false);
                *self.side(source) = None;
            }
            Operation::Install { version, offline } => {
                if version != VERSION {
                    return Err("安装版本已变化，请重新查看来源和许可。");
                }
                if offline != runtime::offline(&self.dir) {
                    return Err("安装来源已变化，请重新核对。");
                }
                self.start(false, move |task, dir| {
                    runtime::install(&dir, &task, offline)?;
                    Ok(None)
                })?;
            }
            Operation::Uninstall => {
                if self.job.is_some() {
                    return Err(BUSY);
                }
                runtime::uninstall(&self.dir)?;
                self.installed = false;
                self.invalidate(true);
            }
            Operation::Run { source, candidate } => {
                if self.job.is_some() {
                    return Err(BUSY);
                }
                let snapshot = &self.side(source).as_ref().ok_or(MISSING)?.snapshot;
                snapshot.require_ready()?;
                let xml = snapshot.xml.clone();
                let other = if matches!(
                    candidate,
                    Some(campfire_protocol::builds::Candidate::Other { .. })
                ) {
                    let opposite = match source {
                        Source::Current => Source::Target,
                        Source::Target => Source::Current,
                    };
                    Some(
                        self.side(opposite)
                            .as_ref()
                            .ok_or(MISSING)?
                            .snapshot
                            .xml
                            .clone(),
                    )
                } else {
                    None
                };
                if !self.installed {
                    return Err("请先安装可选的 PoB2 计算器。");
                }
                let input = worker::Input {
                    source,
                    xml,
                    other,
                    candidate,
                };
                self.start(true, move |task, dir| {
                    worker::run(&dir, &task, input).map(Some)
                })?;
            }
            Operation::Cancel { id } => {
                if let Some(job) = &self.job
                    && job.task.progress.lock().is_ok_and(|p| p.id == id)
                {
                    job.task.cancel();
                    job.task.update("正在取消", None);
                }
            }
        }
        Ok(self.state())
    }
}

fn handle(stream: &mut TcpStream, token: &str, store: &Mutex<Store>) -> io::Result<()> {
    let req: Request = header(
        stream,
        Instant::now() + Duration::from_secs(2),
        PACKET_LIMIT,
    )?;
    if req.token != token {
        return Ok(());
    }
    let result = store
        .lock()
        .map_err(|_| OFFLINE)
        .and_then(|mut inner| inner.apply(&req.scope, req.op));
    let reply = match result {
        Ok(state) => Reply::State {
            state: Box::new(state),
        },
        Err(message) => Reply::Error {
            message: message.into(),
        },
    };
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    packet(stream, &reply, RESPONSE_LIMIT)
}

pub struct Controller {
    store: Arc<Mutex<Store>>,
    stopped: Arc<AtomicBool>,
    listener: Option<thread::JoinHandle<()>>,
    endpoint: PathBuf,
    port: u16,
}

impl Controller {
    pub fn new(dir: &Path) -> Self {
        let mut this = Self {
            store: Arc::new(Mutex::new(Store::new(dir))),
            stopped: Arc::new(AtomicBool::new(false)),
            listener: None,
            endpoint: dir.join(ENDPOINT),
            port: 0,
        };
        let _ = this.open();
        this
    }

    fn open(&mut self) -> io::Result<()> {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        self.port = socket.local_addr()?.port();
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| io::Error::other(OFFLINE))?;
        let token = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let ep = Endpoint {
            token: token.clone(),
            port: self.port,
        };
        let stop = self.stopped.clone();
        let store = self.store.clone();
        self.listener = Some(
            thread::Builder::new()
                .name("campfire-builds-ipc".into())
                .spawn(move || {
                    while let Ok((mut peer, _)) = socket.accept() {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        let _ = handle(&mut peer, &token, &store);
                    }
                })?,
        );
        fs::write(&self.endpoint, serde_json::to_vec(&ep)?)
    }

    pub fn sync(&self, scope: &str, profile_id: Option<&str>, confirmed_level: Option<u8>) {
        if let Ok(mut store) = self.store.lock() {
            store.sync(scope, profile_id.and_then(Owner::parse), confirmed_level)
        }
    }

    #[allow(dead_code)] // Called by the shared journal when an identity retires.
    pub fn forget(&self, profile_id: &str) -> Result<()> {
        self.store
            .lock()
            .map_err(|_| OFFLINE)?
            .forget(&Owner::parse(profile_id).ok_or(UNKNOWN)?)
    }

    /// A private, single-use handoff to the advisor. The desktop decides
    /// whether to render a draft. This never talks to a model or sends data.
    #[allow(dead_code)]
    pub fn claim_question(&self, scope: &str, ticket: &str) -> Result<String> {
        let mut store = self.store.lock().map_err(|_| OFFLINE)?;
        if !valid_scope(scope) || store.scope != scope || store.owner.is_none() {
            return Err(STALE);
        }
        store.tick(Instant::now());
        if !store
            .question
            .as_ref()
            .is_some_and(|pending| pending.id == ticket)
        {
            return Err(question::EXPIRED);
        }
        Ok(store.question.take().ok_or(question::EXPIRED)?.text)
    }

    #[allow(dead_code)] // Shared, read-only voice actions.
    pub fn next_hint(&self, scope: &str) -> Option<String> {
        self.hint(scope, false)
    }

    #[allow(dead_code)]
    pub fn attributes_hint(&self, scope: &str) -> Option<String> {
        self.hint(scope, true)
    }

    fn hint(&self, scope: &str, attributes: bool) -> Option<String> {
        let store = self.store.lock().ok()?;
        if !valid_scope(scope)
            || scope != store.scope
            || store.owner.is_none()
            || store.storage_error
        {
            return None;
        }
        if attributes {
            store.book.attributes()
        } else {
            store.book.next(store.level)
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = fs::remove_file(&self.endpoint);
        if let Some(handle) = self.listener.take() {
            let _ = TcpStream::connect_timeout(
                &(Ipv4Addr::LOCALHOST, self.port).into(),
                Duration::from_millis(120),
            );
            let _ = handle.join();
        }
        if let Ok(mut s) = self.store.lock()
            && let Some(job) = s.job.take()
        {
            job.task.cancel();
            let _ = job.handle.join();
        }
    }
}
