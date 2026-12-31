//! Volatile, scoped encounter aid. A map can suggest a name, never a
//! formation or a combat transition. No access to chat, pixels or models.
mod advice;
mod shortcut;
pub(crate) use shortcut::Shortcut;
#[cfg(test)]
mod tests;

use crate::{
    engine::{Adapter, Engine},
    pins::Pins,
};
use campfire_protocol::{
    pins::{STALE, valid_scope},
    tactics::{Context, Formation, Operation, Response},
};
use std::time::{Duration, Instant};

const CHECK: Duration = Duration::from_secs(120);
const FIGHT: Duration = Duration::from_secs(45);
const READ_PROMPT: Duration = Duration::from_millis(500);

struct Transfer {
    from: u64,
    map: String,
    formation: Formation,
    until: Instant,
}

#[derive(Default)]
pub struct Controller {
    scope: String,
    epoch: u64,
    context: Context,
    detected: &'static str,
    map: String,
    scene: u32,
    revision: u32,
    formation: Formation,
    combat: bool,
    until: Option<Instant>,
    hidden: bool,
    season: bool,
    expired: bool,
    muted: bool,
    transfer: Option<Transfer>,
    hotkey_off: bool,
    armed: bool,
    visible_since: Option<Instant>,
}

impl Controller {
    pub fn sync<A: Adapter>(
        &mut self,
        engine: &Engine<A>,
        now: u64,
        enabled: bool,
        pins: Option<&Pins>,
    ) {
        let (context, name, quiet) = engine.tactics_context(now);
        let now = Instant::now();
        let epoch = engine.map_epoch();
        let scope = engine.scene_scope();
        let leg = engine.tactics_departure();
        if epoch != self.epoch
            && scope == self.scope
            && self.context == Context::Town
            && leg == Some(self.epoch)
            && !self.expired
            && !self.combat
            && let Some(until) = self.until.filter(|t| *t > now)
            && self.formation != Formation::default()
        {
            self.transfer = Some(Transfer {
                from: self.epoch,
                map: self.map.clone(),
                formation: self.formation.clone(),
                until,
            });
        }
        if self.scope != scope
            || self
                .transfer
                .as_ref()
                .is_some_and(|d| leg != Some(d.from) || d.until <= now)
        {
            self.transfer = None;
        }
        self.align(&scope, epoch, (context, name), !enabled || quiet, now, pins);
        if context != Context::Loading
            && let Some(d) = self.transfer.take()
            && context == Context::Field
            && name == d.map
        {
            // Only hand-written planning facts survive this one transition.
            // The expiry is not extended, and no combat status is inherited.
            self.formation = d.formation;
            self.until = Some(d.until);
            self.bump();
            self.prompt(pins);
        }
    }

    pub fn hotkey(&self) -> bool {
        !self.hotkey_off
    }

    // A fresh chord may confirm a deployment only after the game-only
    // prompt has actually been displayed for this exact formation.
    pub fn activate(&mut self, scope: &str, pins: Option<&Pins>, now: Instant) -> bool {
        if !self.hotkey()
            || self.scope != scope
            || !(self.armed || self.combat)
            || self.expire(now, pins)
            || !self
                .visible_since
                .is_some_and(|t| now.saturating_duration_since(t) >= READ_PROMPT)
        {
            return false;
        }
        let revision = self.revision;
        let op = if self.combat {
            Operation::Dismiss { revision }
        } else {
            Operation::Confirm { revision }
        };
        self.at(scope, op, pins, now).is_ok()
    }

    fn align(
        &mut self,
        scope: &str,
        epoch: u64,
        location: (Context, &'static str),
        muted: bool,
        now: Instant,
        pins: Option<&Pins>,
    ) {
        let (context, name) = location;
        let moved = self.scope != scope
            || self.epoch != epoch
            || self.context != context
            || self.detected != name;
        let quiet_changed = self.muted != muted;
        self.muted = muted;
        if moved {
            if self.scope != scope {
                self.season = false;
            }
            self.scope = scope.into();
            self.epoch = epoch;
            self.context = context;
            self.detected = name;
            self.reset(pins);
            self.prompt(pins);
        } else if !self.expire(now, pins) && quiet_changed && !self.combat {
            self.prompt(pins);
        }
    }

    fn expire(&mut self, now: Instant, pins: Option<&Pins>) -> bool {
        let visible = (self.combat || self.armed)
            .then(|| pins.and_then(|p| p.tactic_visibility(&self.scope)))
            .flatten();
        if visible == Some(campfire_protocol::pins::Visibility::Visible) {
            self.visible_since.get_or_insert(now);
        } else {
            self.visible_since = None;
        }
        let lost = (self.combat || self.armed) && pins.is_some() && visible.is_none();
        if lost || self.until.is_some_and(|t| t <= now) {
            // Keep only the editable draft inside this exact scene. The pin,
            // evidence and final confirmation must all be renewed.
            self.bump();
            self.expired = true;
            self.armed = false;
            self.visible_since = None;
            self.combat = false;
            self.until = None;
            if let Some(p) = pins {
                p.tactic(&self.scope, None, None);
            }
            return true;
        }
        false
    }

    fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
    }

    fn reset(&mut self, pins: Option<&Pins>) {
        self.bump();
        self.scene = self.revision;
        self.formation = Formation::default();
        self.map = self.detected.into();
        self.expired = false;
        self.armed = false;
        self.visible_since = None;
        self.until = None;
        self.combat = false;
        if let Some(p) = pins {
            p.tactic(&self.scope, None, None);
        }
    }

    fn prompt(&mut self, pins: Option<&Pins>) {
        self.armed = false;
        self.visible_since = None;
        let Some(p) = pins else { return };
        let line = match self.context {
            _ if self.muted || self.hidden || !self.season || self.hotkey_off => None,
            Context::Town => Some("Ctrl+Shift+T  ·  战前配兵"),
            Context::Field
                if self.detected == self.map
                    && !self.expired
                    && self.until.is_some()
                    && self.formation.rows.iter().any(Option::is_some)
                    && self.formation.allies != Default::default() =>
            {
                self.armed = true;
                Some("我已开战  ·  Ctrl+Shift+T")
            }
            Context::Field => Some("Ctrl+Shift+T  ·  核对敌我阵容"),
            _ => None,
        };
        p.tactic(
            &self.scope,
            line,
            if self.armed { self.until } else { None },
        );
    }

    pub fn request(&mut self, scope: &str, op: Operation, pins: Option<&Pins>) -> Response {
        self.at(scope, op, pins, Instant::now())
    }

    fn at(&mut self, scope: &str, op: Operation, pins: Option<&Pins>, now: Instant) -> Response {
        use Operation::*;
        if !valid_scope(scope) || scope != self.scope {
            return Err(STALE.into());
        }
        self.expire(now, pins);
        let revision = match &op {
            Status => self.revision,
            Select { revision, .. }
            | Preview { revision, .. }
            | Confirm { revision }
            | Edit { revision }
            | Finish { revision }
            | Dismiss { revision }
            | Hints { revision, .. } => *revision,
            Hotkey { revision, .. } => *revision,
        };
        if revision != self.revision {
            return Err("场次或阵容已变，请重新核对。".into());
        }
        match op {
            Status => {}
            Select { map, .. } => {
                if self.context == Context::Loading || !crate::poe2::Poe2.atlas().battlefield(&map)
                {
                    return Err("请从本版战场列表中选择。".into());
                }
                let first_selection = self.map.is_empty().then_some(self.scene);
                self.reset(pins);
                // A crop explicitly chosen before picking the first map is
                // still local to this scene. Later switches always erase it.
                if let Some(scene) = first_selection {
                    self.scene = scene;
                }
                self.season = true;
                self.map = map;
                self.until = Some(now + CHECK);
            }
            Finish { .. } => self.reset(pins),
            Dismiss { .. } => {
                self.armed = false;
                self.visible_since = None;
                if let Some(p) = pins {
                    p.tactic(scope, None, None)
                }
                if self.combat {
                    self.combat = false;
                    self.until = None;
                    self.expired = true;
                }
                self.bump();
            }
            Hints { enabled, .. } | Hotkey { enabled, .. } => {
                if matches!(op, Hotkey { .. }) {
                    self.hotkey_off = !enabled;
                } else {
                    self.season |= enabled;
                    self.hidden = !enabled;
                }
                if !self.combat {
                    self.prompt(pins);
                }
                self.bump();
            }
            Preview { .. } | Edit { .. } => {
                if self.map.is_empty() {
                    return Err("请先选战场。".into());
                }
                // Entering the editor invalidates the old advice before a new
                // formation is proposed. Edits never count as a fresh battle.
                if let Some(p) = pins {
                    p.tactic(scope, None, None)
                }
                self.combat = false;
                self.armed = false;
                self.expired = true;
                self.visible_since = None;
                self.bump();
                self.until = None;
                if let Preview { formation, .. } = op {
                    if formation
                        .rows
                        .iter()
                        .flatten()
                        .any(|s| matches!(s.count, Some(0 | 10000..)))
                    {
                        return Err("人数可留空或填 1 到 9999。".into());
                    }
                    self.formation = formation;
                    self.season = true;
                    self.expired = false;
                    self.until = Some(now + CHECK);
                    self.prompt(pins);
                }
            }
            Confirm { .. } => {
                if self.combat
                    || self.expired
                    || self.map.is_empty()
                    || self.formation.rows.iter().all(Option::is_none)
                    || self.formation.allies == Default::default()
                {
                    return Err("请核对当前敌兵和实际出阵的友军。".into());
                }
                match self.context {
                    Context::Town | Context::Loading | Context::Other => {
                        return Err("当前还不在战场。".into());
                    }
                    Context::Field if self.map != self.detected => {
                        return Err("所选战场与当前地图不同。".into());
                    }
                    _ => {}
                }
                self.combat = true;
                self.armed = false;
                self.visible_since = None;
                self.until = Some(now + FIGHT);
                self.bump();
                if let Some(p) = pins {
                    p.tactic(
                        scope,
                        Some(&advice::plan(&self.formation, true)),
                        self.until,
                    );
                }
            }
        }
        Ok(campfire_protocol::tactics::Status {
            revision: self.revision,
            scene: self.scene,
            map: self.map.clone(),
            detected: self.detected.into(),
            context: self.context,
            combat: self.combat,
            remaining: self
                .until
                .map(|t| (t.saturating_duration_since(now).as_millis() as u64).div_ceil(1000)),
            formation: self.formation.clone(),
            expired: self.expired,
            advice: if self.expired {
                "上次核对已失效。请按本场重新核对双方。".into()
            } else {
                advice::plan(&self.formation, self.combat)
            },
            pin: pins.and_then(|p| p.tactic_visibility(scope)),
            hints: self.season && !self.hidden,
            hotkey: self.hotkey(),
            armed: self.armed,
        })
    }
}
