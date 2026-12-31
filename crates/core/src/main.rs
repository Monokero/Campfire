#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
pub mod advisor;
#[cfg(windows)]
mod builds;
mod deepseek;
mod engine;
mod journal;
mod model;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
pub mod perception;
#[cfg(windows)]
pub mod pins;
mod poe2;
#[cfg(windows)]
mod price_key;
#[cfg(windows)]
mod tactics;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod update;
mod voice;
#[cfg(windows)]
mod voice_input;
use campfire_protocol::{Action, Endpoint, Request, directory, invoke};
use engine::Engine;
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

enum Incoming {
    Game(Action),
    #[cfg(windows)]
    Input(campfire_protocol::voice_input::VoiceRequest),
    #[cfg(windows)]
    Perception(campfire_protocol::perception::PerceptionRequest),
    #[cfg(windows)]
    Tactics(campfire_protocol::tactics::TacticsRequest),
    #[cfg(windows)]
    Advisor(campfire_protocol::advisor::Request),
}

fn receive(stream: &TcpStream, token: &str) -> Option<Incoming> {
    stream
        .set_read_timeout(Some(Duration::from_millis(400)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .ok()?;
    let mut buf = String::new();
    BufReader::new(stream).take(4096).read_line(&mut buf).ok()?;
    if !buf.ends_with('\n') {
        return None;
    }
    if let Ok(req) = serde_json::from_str::<Request>(&buf) {
        return (req.token == token).then_some(Incoming::Game(req.action));
    }
    #[cfg(windows)]
    if let Ok(req) = serde_json::from_str::<campfire_protocol::voice_input::VoiceRequest>(&buf) {
        return (req.token == token).then_some(Incoming::Input(req));
    }
    #[cfg(windows)]
    if let Ok(req) = serde_json::from_str::<campfire_protocol::perception::PerceptionRequest>(&buf)
    {
        return (req.token == token).then_some(Incoming::Perception(req));
    }
    #[cfg(windows)]
    if let Ok(req) = serde_json::from_str::<campfire_protocol::tactics::TacticsRequest>(&buf) {
        return (req.token == token).then_some(Incoming::Tactics(req));
    }
    #[cfg(windows)]
    if let Ok(req) = serde_json::from_str::<campfire_protocol::advisor::Request>(&buf) {
        return (req.token == token).then_some(Incoming::Advisor(req));
    }
    None
}

#[cfg(windows)]
fn sync_tools(
    engine: &mut Engine<poe2::Poe2>,
    advisor: &mut advisor::Controller,
    builds: &builds::Controller,
    now: u64,
) {
    let was_enabled = engine.cloud.enabled;
    let scope = engine.scene_scope();
    let owner = engine.journal.tool_profile();
    builds.sync(&scope, owner.map(|v| v.0), owner.and_then(|v| v.1));
    advisor.sync(
        &scope,
        owner.map(|v| v.0),
        &mut engine.cloud,
        &mut engine.ledger,
    );
    engine.cloud_guard(was_enabled);
    // Invalidate the active binding before attempting disk cleanup. An
    // inaccessible old file cannot be attached to a new or reused slot.
    engine.journal.sweep_retired(now, |id| {
        let memory_removed = advisor.remove_profile(id, &mut engine.ledger).is_ok();
        let builds_removed = builds.forget(id).is_ok();
        memory_removed && builds_removed
    });
}

fn serve(inherit: bool) -> io::Result<()> {
    let mut engine = Engine::new(poe2::Poe2);
    let mut listen = None;
    let offset = if inherit {
        let prior: campfire_protocol::Snapshot =
            serde_json::from_reader(io::stdin().lock().take(512 * 1024))?;
        if !prior.sensing.status.is_empty() {
            listen = Some(prior.sensing.status != "paused");
        }
        engine.inherit_idle(prior)?
    } else {
        0
    };
    let dir = directory();
    fs::create_dir_all(&dir)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("daemon.lock"))?;
    lock.try_lock()
        .map_err(|_| io::Error::other("Campfire is already running"))?;
    engine.journal.attach_profiles(&dir);
    engine.attach_models(&dir);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    let token = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let endpoint = Endpoint {
        port: listener.local_addr()?.port(),
        token,
    };
    let file = dir.join("endpoint.json");
    fs::write(&file, serde_json::to_vec(&endpoint)?)?;
    let start = Instant::now();
    let mut watcher = poe2::watch::Watcher::new();
    if let Some(enabled) = listen {
        watcher.enable(enabled)
    }
    let mut speaker = voice::Speaker::default();
    #[cfg(windows)]
    let mode = overlay::Mode::detect();
    #[cfg(windows)]
    let live = mode == overlay::Mode::Game && std::env::var_os("CAMPFIRE_DATA_DIR").is_none();
    #[cfg(windows)]
    let perception = perception::Controller::new(live);
    #[cfg(windows)]
    let mut advisor = advisor::Controller::new(&dir);
    #[cfg(windows)]
    let builds = builds::Controller::new(&dir);
    #[cfg(windows)]
    let mut microphone = voice_input::Controller::new(live);
    #[cfg(windows)]
    let mut voice_target = overlay::Target::new(mode);
    #[cfg(windows)]
    let mut hint_epoch = engine.map_epoch();
    #[cfg(windows)]
    if live {
        price_key::start(perception.watcher());
    }
    #[cfg(windows)]
    let pins = pins::Pins::start(mode, &dir);
    #[cfg(windows)]
    let tools = engine::LocalTools {
        pins: pins.as_ref(),
        items: &perception,
        builds: Some(&builds),
    };
    #[cfg(windows)]
    if let Some(pins) = &pins {
        pins.sync(&engine.scene_scope());
    }
    #[cfg(windows)]
    let mut tray = match mode {
        overlay::Mode::Hidden => None,
        _ => tray::Tray::start(
            engine.muted(),
            mode == overlay::Mode::Preview,
            pins.as_ref().map(pins::Pins::tray),
        ),
    };
    #[cfg(windows)]
    let mut panel = overlay::Overlay::start(mode);
    #[cfg(windows)]
    let mut reading_notice = false;
    #[cfg(windows)]
    let mut controls = overlay::Controls::new(&dir, mode);
    #[cfg(windows)]
    engine.journal.configure_checklist(controls.priorities());
    #[cfg(windows)]
    let mut tactics = tactics::Controller::default();
    #[cfg(windows)]
    let mut tactic_key = tactics::Shortcut::default();
    #[cfg(windows)]
    let mut updates = update::Updates::new();
    if engine.voice {
        engine.voice = speaker.enable()
    }
    loop {
        #[cfg(windows)]
        if updates.poll() {
            campfire_protocol::desktop::close_all();
            break;
        }
        let now = offset + start.elapsed().as_millis() as u64;
        let due = engine.alert_due(now);
        if watcher.poll(&mut engine, now, due) {
            speaker.stop();
        }
        #[cfg(windows)]
        {
            sync_tools(&mut engine, &mut advisor, &builds, now);
            let scope = engine.scene_scope();
            perception.sync(&scope);
            if let Some(pins) = &pins {
                pins.sync(&scope);
                if hint_epoch != engine.map_epoch() {
                    hint_epoch = engine.map_epoch();
                    pins.dismiss_hint();
                }
                if let Some(line) = perception.take_hint(&scope) {
                    let _ = pins.hint(&scope, &line);
                }
            }
            tactics.sync(&engine, now, controls.enabled(), pins.as_ref());
            if live
                && tactic_key.hit(
                    tactics.hotkey() && voice_target.bounds(engine.recovered_client()).is_some(),
                )
            {
                let map = engine.map_epoch();
                if watcher.poll(&mut engine, now, true) {
                    speaker.stop();
                }
                if map == engine.map_epoch()
                    && scope == engine.scene_scope()
                    && voice_target.bounds(engine.recovered_client()).is_some()
                    && tactic_key.same_client()
                    && !tactics.activate(&scope, pins.as_ref(), Instant::now())
                {
                    tactic_key.open(&scope, map);
                }
            }
            let game =
                microphone.wants_game() && voice_target.bounds(engine.recovered_client()).is_some();
            microphone.tick(&scope, game, engine.muted(), |intent| {
                if watcher.poll(&mut engine, now, true) {
                    speaker.stop()
                }
                if engine.scene_scope() != scope
                    || voice_target.bounds(engine.recovered_client()).is_none()
                {
                    return false;
                }
                if hint_epoch != engine.map_epoch() {
                    hint_epoch = engine.map_epoch();
                    if let Some(pins) = &pins {
                        pins.dismiss_hint();
                    }
                }
                engine.local_tool(intent, &tools, now, true).is_ok()
            });
        }
        #[cfg(windows)]
        if let Some(panel) = panel.as_ref() {
            for token in panel.clicks.try_iter() {
                if !controls.enabled() {
                    continue;
                }
                let now = offset + start.elapsed().as_millis() as u64;
                if watcher.poll(&mut engine, now, true) {
                    speaker.stop();
                }
                engine.checklist_click(token, now);
            }
        }
        match listener.accept() {
            Ok((mut client, _)) => {
                client.set_nonblocking(false)?;
                let request = receive(&client, &endpoint.token);
                #[cfg(windows)]
                if let Some(Incoming::Advisor(req)) = request {
                    use campfire_protocol::advisor::Op;
                    if matches!(
                        req.advisor,
                        Op::Confirm { .. }
                            | Op::Preference { .. }
                            | Op::OpenSource { .. }
                            | Op::BuildDraft { .. }
                    ) {
                        let now = offset + start.elapsed().as_millis() as u64;
                        if watcher.poll(&mut engine, now, true) {
                            speaker.stop()
                        }
                        sync_tools(&mut engine, &mut advisor, &builds, now);
                    }
                    let was_enabled = engine.cloud.enabled;
                    let result = advisor.handle(
                        req,
                        &mut client,
                        &mut engine.cloud,
                        &mut engine.ledger,
                        &builds,
                    );
                    engine.cloud_guard(was_enabled);
                    let mut line = serde_json::to_vec(&result)?;
                    line.push(b'\n');
                    let _ = client.write_all(&line);
                    continue;
                }
                #[cfg(windows)]
                if let Some(Incoming::Input(req)) = request {
                    let result = microphone.request(&req.scope, req.voice);
                    let mut line = serde_json::to_vec(&result)?;
                    line.push(b'\n');
                    let _ = client.write_all(&line);
                    continue;
                }
                #[cfg(windows)]
                if let Some(Incoming::Perception(req)) = request {
                    if matches!(
                        req.perception,
                        campfire_protocol::perception::Control::Clear
                            | campfire_protocol::perception::Control::Shortcut { enabled: false }
                            | campfire_protocol::perception::Control::Quick { enabled: false }
                    ) && req.scope == engine.scene_scope()
                    {
                        advisor.clear(&mut engine.ledger)
                    }
                    let result = perception.request(&req.scope, req.perception);
                    let mut line = serde_json::to_vec(&result)?;
                    line.push(b'\n');
                    let _ = client.write_all(&line);
                    continue;
                }
                #[cfg(windows)]
                if let Some(Incoming::Tactics(req)) = request {
                    let now = offset + start.elapsed().as_millis() as u64;
                    if watcher.poll(&mut engine, now, true) {
                        speaker.stop();
                    }
                    if let Some(pins) = &pins {
                        pins.sync(&engine.scene_scope());
                    }
                    tactics.sync(&engine, now, controls.enabled(), pins.as_ref());
                    let result = tactics.request(&req.scope, req.tactics, pins.as_ref());
                    let mut line = serde_json::to_vec(&result)?;
                    line.push(b'\n');
                    let _ = client.write_all(&line);
                    continue;
                }
                if let Some(Incoming::Game(mut action)) = request {
                    let now = offset + start.elapsed().as_millis() as u64;
                    if let Action::Watch(on) = action {
                        watcher.enable(on)
                    }
                    let force = !matches!(action, Action::State) || engine.alert_due(now);
                    if watcher.poll(&mut engine, now, force) {
                        speaker.stop();
                    }
                    #[cfg(windows)]
                    let local_command = engine.review_local(&action);
                    #[cfg(windows)]
                    let feedback = engine.manual_tool(&mut action, &tools, now);
                    #[cfg(windows)]
                    if controls.handle(&mut action) {
                        engine.journal.configure_checklist(controls.priorities());
                    }
                    #[cfg(windows)]
                    updates.handle(&mut action);
                    if !matches!(
                        action,
                        Action::State
                            | Action::ClearContext
                            | Action::Chat(campfire_protocol::chat::Command {
                                operation: campfire_protocol::chat::Operation::Find { .. }
                                    | campfire_protocol::chat::Operation::Review { .. },
                                ..
                            })
                    ) {
                        speaker.stop();
                    }
                    if matches!(action, Action::Voice(true)) && !speaker.enable() {
                        action = Action::Voice(false);
                    }
                    let stop = matches!(action, Action::Stop);
                    #[cfg(windows)]
                    if matches!(
                        action,
                        Action::ClearContext
                            | Action::Model(_)
                            | Action::ModelAuto(_)
                            | Action::Deepseek(_)
                            | Action::Stop
                    ) {
                        advisor.clear(&mut engine.ledger);
                    }
                    #[cfg(windows)]
                    let resync = !matches!(action, Action::State);
                    let mut snapshot = engine.update_ms(action, now);
                    #[cfg(windows)]
                    if resync {
                        sync_tools(&mut engine, &mut advisor, &builds, now);
                        snapshot.campaign.cleanup_pending = engine.journal.cleanup_pending();
                    }
                    #[cfg(windows)]
                    if let Some(chat) = &mut snapshot.chat {
                        chat.feedback = feedback;
                        chat.local_command = local_command;
                    }
                    #[cfg(windows)]
                    {
                        perception.sync(&engine.scene_scope());
                        snapshot.perception = perception.signal();
                        snapshot.tactics_open =
                            tactic_key.next(&engine.scene_scope(), engine.map_epoch());
                    }
                    #[cfg(windows)]
                    if let Some(pins) = &pins {
                        pins.sync(&engine.scene_scope());
                    }
                    #[cfg(windows)]
                    if stop || engine.muted() {
                        microphone.stop();
                    }
                    #[cfg(windows)]
                    snapshot.update.clone_from(&updates.status);
                    #[cfg(windows)]
                    {
                        snapshot.overlay = Some(controls.describe(
                            engine.checklist_summary(now),
                            panel.as_ref().is_some_and(overlay::Overlay::available),
                        ));
                    }
                    let mut line = serde_json::to_vec(&snapshot)?;
                    line.push(b'\n');
                    let _ = client.write_all(&line);
                    if stop {
                        break;
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                engine.tick_ms(now);
                std::thread::sleep(Duration::from_millis(75));
            }
            Err(e) => return Err(e),
        }
        #[cfg(windows)]
        if let Some(icon) = tray.as_mut() {
            icon.sync(engine.muted(), updates.ready())
        }
        #[cfg(windows)]
        if let Some(panel) = panel.as_mut() {
            let now = offset + start.elapsed().as_millis() as u64;
            let enabled = controls.enabled();
            let notice = engine.field_notice(now, || enabled && panel.foreground());
            if reading_notice && notice.is_none() {
                speaker.stop();
                reading_notice = false;
            }
            if let Some(line) = &engine.speech {
                reading_notice = notice == Some(line.as_str());
            }
            let map = if enabled { engine.checklist(now) } else { None };
            panel.sync(map, notice);
        }
        if let Some(line) = engine.speech.take() {
            speaker.say(&line);
        }
    }
    engine.journal.finish_login();
    speaker.stop();
    #[cfg(windows)]
    drop(pins);
    #[cfg(windows)]
    drop(panel);
    #[cfg(windows)]
    drop(tray);
    let _ = fs::remove_file(file);
    drop(lock);
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let action = match args.next().as_deref() {
        None => return serve(false),
        Some("--inherit-idle") => return serve(true),
        #[cfg(windows)]
        Some("--builds-worker") if args.next().is_none() => return builds::worker(),
        Some("--audit") => {
            return poe2::log::audit(std::path::Path::new(&args.next().unwrap_or_default()));
        }
        Some("--status") => Action::State,
        Some("--deepseek") => {
            let operation = args.next().unwrap_or_default();
            if args.next().is_some() {
                return Err(io::Error::other("DeepSeek credentials use stdin only"));
            }
            let mut key = String::new();
            if operation != "delete" {
                io::stdin().lock().take(300).read_line(&mut key)?;
            }
            Action::Deepseek(
                campfire_protocol::credential::Change::new(&operation, &key)
                    .map_err(io::Error::other)?,
            )
        }
        Some("--stop") => Action::Stop,
        Some("--send") => serde_json::from_str(&args.next().unwrap_or_default())?,
        _ => {
            return Err(io::Error::other(
                "Use --audit <Client.txt>, --status, --stop or --send <JSON>",
            ));
        }
    };
    let mut snapshot = invoke(action)?;
    // Real-profile CLI diagnostics remain shareable without printing names.
    // Isolated QA uses the CLI as the Tauri bridge with synthetic data only.
    if std::env::var_os("CAMPFIRE_DATA_DIR").is_none() {
        snapshot.campaign.profiles.clear();
        snapshot.campaign.candidates.clear();
    }
    println!("{}", serde_json::to_string(&snapshot)?);
    Ok(())
}
