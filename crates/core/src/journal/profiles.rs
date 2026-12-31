//! Identity stays on the local workbench. Evidence is scoped to one login;
//! startup can resume a bound identity only after the adapter verifies a live login.
use super::*;
use campfire_protocol::{Character, Profile};
use std::collections::BTreeSet;

const LIMIT: usize = 256;
const SUGGESTIONS: usize = 12;

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 40
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn yes() -> bool {
    true
}

/// A local proof of continuity, not a copy of any message or character name.
#[derive(Clone, Serialize, Deserialize)]
pub struct Resume {
    pub pid: u32,
    pub login: [u8; 32],
    pub offset: u64,
    pub guard: [u8; 32],
    pub profile: Option<u16>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Save {
    pub profile: u16,
    pub auto_check: bool,
    pub slots: Vec<BTreeMap<String, String>>,
    #[serde(default = "yes")]
    pub auto_switch: bool,
    #[serde(default)]
    pub people: BTreeMap<u16, Character>,
    // A key belongs to one binding, never to a slot number or a name.
    // Old saves acquire one lazily after the first confirmed activation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    local_keys: BTreeMap<u16, String>,
    // Durable deletion queue. No name or other character data is retained.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) retired_keys: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    removed: std::collections::BTreeSet<u16>,
    #[serde(default)]
    pub(super) explicit_creation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resume: Option<Resume>,
}

impl Default for Save {
    fn default() -> Self {
        Self {
            profile: 1,
            auto_check: true,
            slots: vec![BTreeMap::new(); 3],
            auto_switch: true,
            people: BTreeMap::new(),
            local_keys: BTreeMap::new(),
            retired_keys: BTreeSet::new(),
            removed: Default::default(),
            explicit_creation: false,
            resume: None,
        }
    }
}

impl Save {
    fn valid_keys(&self) -> bool {
        let mut distinct = HashSet::new();
        self.local_keys.keys().all(|p| self.people.contains_key(p))
            && self
                .local_keys
                .values()
                .chain(&self.retired_keys)
                .all(|id| {
                    id.len() == 32
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                        && distinct.insert(id)
                })
    }

    fn unlink(&mut self, profile: u16) -> Option<Character> {
        let actor = self.people.remove(&profile)?;
        if let Some(id) = self.local_keys.remove(&profile) {
            self.retired_keys.insert(id);
        }
        Some(actor)
    }

    pub fn valid(&self, version: u8) -> bool {
        let size = self.slots.len();
        let mut known = HashSet::new();
        (3..=LIMIT).contains(&size)
            && (version == 3
                || (size == 3 && self.people.is_empty() && self.retired_keys.is_empty()))
            && self.valid_keys()
            && (1..=size).contains(&(self.profile as usize))
            && !self.removed.contains(&self.profile)
            && self.removed.iter().all(|p| {
                (1..=size).contains(&(*p as usize))
                    && !self.people.contains_key(p)
                    && self.slots[*p as usize - 1].is_empty()
            })
            && self.people.iter().all(|(&id, actor)| {
                (1..=size).contains(&(id as usize))
                    && valid_name(&actor.name)
                    && actor.level <= 100
                    && actor.class.chars().count() <= 35
                    && actor.class.chars().all(|c| c.is_alphanumeric() || c == '·')
                    && known.insert(&actor.name)
            })
    }

    fn owner(&self, name: &str) -> Option<u16> {
        self.people
            .iter()
            .find_map(|(&p, actor)| (actor.name == name).then_some(p))
    }

    fn blank(&mut self) -> Option<u16> {
        if let Some(id) = self.removed.pop_first() {
            return Some(id);
        }
        if self.slots.len() == LIMIT {
            return None;
        }
        self.slots.push(BTreeMap::new());
        Some(self.slots.len() as u16)
    }

    fn unused(&self) -> Option<u16> {
        // Never infer ownership of existing progress, even for the active slot.
        std::iter::once(self.profile)
            .chain(1..=self.slots.len() as u16)
            .find(|p| {
                !self.removed.contains(p)
                    && self.slots[*p as usize - 1].is_empty()
                    && !self.people.contains_key(p)
            })
    }

    fn available(&mut self) -> Option<u16> {
        self.unused().or_else(|| self.blank())
    }

    fn after_delete(&mut self, deleted: u16) -> u16 {
        if let Some(slot) = self.unused() {
            return slot;
        }
        if let Some(slot) = self.removed.iter().copied().find(|&id| id != deleted) {
            self.removed.remove(&slot);
            return slot;
        }
        if self.slots.len() < LIMIT {
            self.slots.push(BTreeMap::new());
            return self.slots.len() as u16;
        }
        self.removed.remove(&deleted);
        deleted
    }
}

#[derive(Default)]
pub(super) struct Identity {
    confirmed: bool,
    pub(super) revision: u32,
    pub(super) source: &'static str,
    pub(super) delete_error: bool,
    current: Option<Resume>,
    manual_checkpoint: Option<(Resume, Option<String>)>,
    recent: Vec<Character>,
    peers: HashSet<String>,
}

pub enum Recognition {
    Unknown,
    Same,
    Changed,
}

impl Journal {
    pub fn name(&self) -> &str {
        self.save
            .people
            .get(&self.save.profile)
            .map_or("", |c| &c.name)
    }

    pub fn revision(&self) -> u32 {
        self.identity.revision + 1
    }

    pub fn locked(&self) -> bool {
        self.save.auto_switch && !self.identity.confirmed && !self.name().is_empty()
    }

    pub fn verified_character(&self) -> bool {
        self.identity.confirmed
            && !self.save_error
            && !self.name().is_empty()
            && !self.identity.peers.contains(self.name())
    }

    /// Local-only owner and last known character level. Never put the owner
    /// in a snapshot, a prompt, a model request, or a log message.
    pub fn tool_profile(&self) -> Option<(&str, Option<u8>)> {
        if !self.verified_character() || self.unreadable || self.path.is_none() {
            return None;
        }
        let level = self.save.people.get(&self.save.profile)?.level;
        let id = self.save.local_keys.get(&self.save.profile)?;
        Some((id.as_str(), (level > 0).then_some(level)))
    }

    pub(super) fn ensure_tool_key(&mut self) {
        let p = self.save.profile;
        if !self.identity.confirmed
            || self.save.local_keys.contains_key(&p)
            || self.name().is_empty()
            || self.identity.peers.contains(self.name())
        {
            return;
        }
        let mut random = [0u8; 16];
        if getrandom::fill(&mut random).is_ok() {
            let key = u128::from_le_bytes(random);
            let id = format!("{key:032x}");
            if !self.save.retired_keys.contains(&id)
                && !self.save.local_keys.values().any(|other| other == &id)
            {
                self.save.local_keys.insert(p, id);
            }
        }
    }

    // A recovered field belongs to a single, already bound slot. Manual
    // reassignment, deletion or a new login cannot activate that field.
    pub fn recovery_slot(&self) -> Option<u16> {
        (self.save.auto_switch
            && !self.unreadable
            && self.identity.current.is_some()
            && !self.name().is_empty()
            && !self.identity.peers.contains(self.name()))
        .then_some(self.save.profile)
    }

    pub(super) fn mode(&self) -> &'static str {
        if !self.save.auto_switch {
            "manual"
        } else if self.identity.confirmed {
            "matched"
        } else {
            "waiting"
        }
    }

    pub(super) fn profiles(&self) -> Vec<Profile> {
        (1..=self.save.slots.len() as u16)
            .filter(|id| !self.save.removed.contains(id))
            .map(|id| Profile {
                id,
                marks: self.save.slots[id as usize - 1].len(),
                character: self.save.people.get(&id).cloned().unwrap_or_default(),
            })
            .collect()
    }

    pub(super) fn candidates(&self) -> Vec<Character> {
        self.identity
            .recent
            .iter()
            .filter(|actor| !self.identity.peers.contains(&actor.name))
            .cloned()
            .collect()
    }

    fn select(&mut self, p: u16, automatic: bool, confirmed: bool) {
        self.reset();
        self.save.profile = p;
        self.save.auto_switch = automatic;
        self.identity.confirmed = confirmed;
        self.identity.source = if confirmed { "confirmed" } else { "" };
        self.identity.delete_error = false;
        self.checkpoint();
        self.identity.revision += 1;
        self.persist();
    }

    pub fn profile(&mut self, s: &str) -> Option<String> {
        let p = if s == "new" {
            self.save.blank()?
        } else {
            s.parse().ok()?
        };
        if p == 0
            || p as usize > self.save.slots.len()
            || self.save.removed.contains(&p)
            || (p == self.save.profile && !self.save.auto_switch)
        {
            return None;
        }
        self.select(p, false, false);
        Some(format!("手动使用档案 {p} · 下次切图重新记录"))
    }

    pub fn auto_switch(&mut self, on: bool) -> bool {
        if self.save.auto_switch == on {
            return false;
        }
        self.select(self.save.profile, on, false);
        true
    }

    /// Removing a different slot never activates it. Slot numbers stay stable
    /// for the other players, including progress imported from v1 or v2.
    pub fn delete_profile(&mut self, input: &str) -> Option<bool> {
        let (revision, raw) = input.split_once(':')?;
        let p: u16 = raw.parse().ok()?;
        if revision.parse::<u32>().ok()? != self.revision()
            || !(1..=self.save.slots.len() as u16).contains(&p)
            || self.save.removed.contains(&p)
            || self.unreadable
        {
            return None;
        }
        let current = self.save.profile == p;
        let previous = self.save.clone();
        let person = self.save.unlink(p);
        // Do not retain a deleted name, even in a list of excluded characters.
        // Existing bindings still switch, new names require an explicit opt-in.
        self.save.explicit_creation |= person.is_some();
        self.save.slots[p as usize - 1].clear();
        self.save.removed.insert(p);
        if current {
            // Prefer an unused, visible slot. If the account has no other
            // blank slots, supply a clean one, never another player's marks.
            self.save.profile = self.save.after_delete(p);
            self.save.resume = self.identity.current.clone();
        }
        self.persist();
        self.identity.delete_error = self.save_error;
        if self.save_error {
            self.save = previous;
            return None;
        }
        self.cleanup_after = 0;
        if let Some(person) = person {
            self.identity.recent.retain(|c| c.name != person.name);
            self.identity.manual_checkpoint = None;
        }
        if current {
            self.identity.confirmed = false;
            self.identity.source = "";
        }
        self.identity.revision += 1;
        Some(current)
    }

    fn checkpoint(&mut self) {
        self.save.resume = self.identity.current.clone().map(|mut session| {
            session.profile = self.identity.confirmed.then_some(self.save.profile);
            session
        });
    }

    pub fn allow_creation(&mut self, revision: &str) {
        if self.save.explicit_creation && revision.parse::<u32>().ok() == Some(self.revision()) {
            self.save.explicit_creation = false;
            self.persist();
            self.save.explicit_creation = self.save_error;
            self.identity.revision += 1;
        }
    }

    pub fn resume_proof(&self) -> Option<&Resume> {
        self.save.resume.as_ref()
    }

    pub fn has_login(&self) -> bool {
        self.identity.current.is_some() || self.identity.manual_checkpoint.is_some()
    }

    pub fn advance_login(&mut self, offset: u64, guard: [u8; 32]) {
        if let Some(stamp) = self.identity.current.as_mut() {
            stamp.offset = offset;
            stamp.guard = guard;
        }
        if let Some((stamp, _)) = self.identity.manual_checkpoint.as_mut() {
            stamp.offset = offset;
            stamp.guard = guard;
        }
    }

    /// A partial login is not proof. An explicit user confirmation can set
    /// the first trusted position, never a history-only match.
    pub fn offer_checkpoint(
        &mut self,
        stamp: Resume,
        peers: HashSet<String>,
        candidate: Option<String>,
    ) {
        self.identity.peers.extend(peers);
        self.identity.manual_checkpoint = Some((stamp, candidate));
    }

    fn accept_checkpoint(&mut self, name: &str) {
        if !self.identity.peers.contains(name)
            && let Some((stamp, candidate)) = &self.identity.manual_checkpoint
            && candidate.as_ref().is_none_or(|known| known == name)
        {
            self.identity.current = Some(stamp.clone());
            self.identity.manual_checkpoint = None;
        }
    }

    pub fn finish_login(&mut self) {
        if self.identity.confirmed && self.identity.current.is_some() && !self.save_error {
            self.checkpoint();
            self.persist();
        }
    }

    /// Only the adapter verifies login continuity. Never create a profile,
    /// update character details or mark an area as a live visit on startup.
    pub fn login(
        &mut self,
        stamp: Resume,
        startup: bool,
        proof: bool,
        peers: HashSet<String>,
        candidate: Option<(String, u8, bool)>,
    ) {
        let prior = self
            .save
            .resume
            .as_ref()
            .filter(|s| proof && s.login == stamp.login);
        self.identity.manual_checkpoint = None;
        self.identity.current = Some(stamp);
        self.identity.peers.extend(peers);
        if !startup {
            if self.identity.confirmed {
                self.checkpoint();
                self.persist();
            }
            return;
        }
        if !self.save.auto_switch || self.unreadable {
            return;
        }
        let (slot, source) = if let Some(previous) = prior {
            if previous.profile != Some(self.save.profile)
                || self.name().is_empty()
                || self.identity.peers.contains(self.name())
                || candidate.as_ref().is_some_and(|(name, level, _)| {
                    name != self.name()
                        || (*level != 0 && *level < self.save.people[&self.save.profile].level)
                })
            {
                return;
            }
            (self.save.profile, "session")
        } else if let Some((name, level, paired)) = candidate {
            let Some(p) = self.save.owner(&name) else {
                return;
            };
            if self.identity.peers.contains(&name)
                || (level != 0 && level < self.save.people[&p].level)
            {
                return;
            }
            (p, if paired { "down" } else { "rank" })
        } else {
            return;
        };
        self.save.profile = slot;
        self.identity.confirmed = true;
        self.identity.source = source;
        self.identity.revision += 1;
        self.checkpoint();
        self.persist();
    }

    /// Explicitly pair an unbound save with a character. The picker must
    /// unbind first to rename, and cannot steal any other profile's name.
    pub fn bind(&mut self, value: &str) -> Option<&'static str> {
        let (revision, raw) = value.split_once(':')?;
        let name = raw.trim();
        if revision.parse::<u32>().ok()? != self.revision() {
            return None;
        }
        let p = self.save.profile;
        if name.is_empty() {
            let previous = self.save.clone();
            self.save.unlink(p)?;
            self.save.auto_switch = false;
            self.save.resume = None;
            self.persist();
            if self.save_error {
                self.save = previous;
                return None;
            }
            self.cleanup_after = 0;
            self.reset();
            self.identity.confirmed = false;
            self.identity.source = "";
            self.identity.delete_error = false;
            self.identity.revision += 1;
            return Some("已解除关联 · 保留全部勾选");
        }
        if name == self.name() {
            self.accept_checkpoint(name);
            self.select(p, true, true);
            return Some("已确认本局角色 · 后续自动识别");
        }
        if !valid_name(name) || !self.name().is_empty() || self.save.owner(name).is_some() {
            return None;
        }
        let who = self.find(name);
        self.save.people.insert(p, who);
        self.accept_checkpoint(name);
        self.select(p, true, true);
        Some("已关联角色 · 后续自动识别")
    }

    fn find(&self, name: &str) -> Character {
        self.identity
            .recent
            .iter()
            .find(|c| c.name == name)
            .cloned()
            .unwrap_or_else(|| Character {
                name: name.to_owned(),
                ..Default::default()
            })
    }

    pub fn session_boundary(&mut self) {
        if self.identity.current.is_some() && self.identity.confirmed {
            self.identity.confirmed = false;
            self.checkpoint();
            self.persist();
        }
        self.identity.confirmed = false;
        self.identity.current = None;
        self.identity.manual_checkpoint = None;
        self.identity.source = "";
        self.identity.peers.clear();
        self.identity.revision += 1;
    }

    pub fn peer(&mut self, name: String) -> bool {
        // A person entering/leaving *our* area is someone else this login.
        self.identity.recent.retain(|c| c.name != name);
        let conflict = self.mode() == "matched" && self.name() == name;
        self.identity.peers.insert(name);
        if conflict {
            self.identity.confirmed = false;
            self.identity.source = "";
            self.checkpoint();
            self.persist();
            self.identity.revision += 1;
        }
        conflict
    }

    pub fn down(&mut self, name: &str, live: bool) -> Recognition {
        self.recognize(self.find(name), live, true)
    }

    pub fn recognize(&mut self, mut actor: Character, live: bool, pair: bool) -> Recognition {
        if self.identity.peers.contains(&actor.name) {
            return Recognition::Unknown;
        }
        if !live && self.save.explicit_creation && self.save.owner(&actor.name).is_none() {
            // A deleted name must not reappear just because the log was replayed.
            return Recognition::Unknown;
        }
        self.identity.recent.retain(|c| c.name != actor.name);
        self.identity.recent.insert(0, actor.clone());
        self.identity.recent.truncate(SUGGESTIONS);
        if !live {
            return Recognition::Unknown;
        }
        let owner = self.save.owner(&actor.name);
        if !pair
            && let Some(old) = owner.and_then(|id| self.save.people.get(&id))
            && actor.level < old.level
        {
            // A name can be reused after deletion or a league change.
            return Recognition::Unknown;
        }
        if self.identity.confirmed
            && owner != Some(self.save.profile)
            && (!pair || self.identity.source == "confirmed")
        {
            // No login boundary: a different level-up cannot supersede our player.
            return Recognition::Unknown;
        }
        // A lone level-up may belong to a party member. It is usable only
        // after the name was previously associated on this machine.
        if !self.save.auto_switch {
            return if owner == Some(self.save.profile) {
                Recognition::Same
            } else {
                Recognition::Unknown
            };
        }
        let Some(p) = owner.or_else(|| {
            (pair && !self.save.explicit_creation)
                .then(|| self.save.available())
                .flatten()
        }) else {
            return Recognition::Unknown;
        };
        let changed = p != self.save.profile || self.locked();
        if let Some(old) = self.save.people.get(&p)
            && actor.level < old.level
        {
            actor = old.clone();
        }
        let update = self.save.people.get(&p) != Some(&actor);
        let source = if pair { "down" } else { "rank" };
        if update {
            self.save.people.insert(p, actor);
        }
        if changed {
            self.select(p, true, true);
            self.identity.source = source;
            Recognition::Changed
        } else {
            if !self.identity.confirmed {
                self.identity.revision += 1;
                self.identity.source = source;
            }
            self.identity.confirmed = true;
            self.checkpoint();
            if update || self.save_error {
                self.persist();
            }
            Recognition::Same
        }
    }

    /// Once identity-aware, reject clicks from an old workbench or a view
    /// captured before the last switch, even after A -> B -> A.
    pub fn scoped_mark<'a>(&self, value: &'a str) -> Option<(&'a str, &'a str)> {
        let (head, status) = value.rsplit_once(':')?;
        if let Some((revision, key)) = head.split_once(':') {
            return (revision.parse::<u32>().ok()? == self.revision()).then_some((key, status));
        }
        (self.save.people.is_empty()
            && self.save.removed.is_empty()
            && !self.save.explicit_creation)
            .then_some((head, status))
    }
}
