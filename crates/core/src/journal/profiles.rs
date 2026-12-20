//! Identity stays on the local workbench. Evidence is scoped to one login;
//! older rows are suggestions only, never authority to reassign a checklist.
use super::*;
use campfire_protocol::{Character, Profile};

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

#[derive(Serialize, Deserialize)]
pub(super) struct Save {
    pub profile: u16,
    pub auto_check: bool,
    pub slots: Vec<BTreeMap<String, String>>,
    #[serde(default = "yes")]
    pub auto_switch: bool,
    #[serde(default)]
    pub people: BTreeMap<u16, Character>,
}

impl Default for Save {
    fn default() -> Self {
        Self {
            profile: 1,
            auto_check: true,
            slots: vec![BTreeMap::new(); 3],
            auto_switch: true,
            people: BTreeMap::new(),
        }
    }
}

impl Save {
    pub fn valid(&self, version: u8) -> bool {
        let size = self.slots.len();
        let mut known = HashSet::new();
        (3..=LIMIT).contains(&size)
            && (version == 3 || (size == 3 && self.people.is_empty()))
            && (1..=size).contains(&(self.profile as usize))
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
        if self.slots.len() == LIMIT {
            return None;
        }
        self.slots.push(BTreeMap::new());
        Some(self.slots.len() as u16)
    }

    fn available(&mut self) -> Option<u16> {
        // Never infer ownership of existing progress, even for the active slot.
        std::iter::once(self.profile)
            .chain(1..=self.slots.len() as u16)
            .find(|p| self.slots[*p as usize - 1].is_empty() && !self.people.contains_key(p))
            .or_else(|| self.blank())
    }
}

#[derive(Default)]
pub(super) struct Identity {
    confirmed: bool,
    revision: u32,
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
            .map(|id| Profile {
                id,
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
            self.save.people.remove(&p)?;
            self.select(p, false, false);
            return Some("已解除关联 · 保留全部勾选");
        }
        if name == self.name() {
            self.select(p, true, true);
            return Some("已确认本局角色 · 后续自动识别");
        }
        if !valid_name(name) || !self.name().is_empty() || self.save.owner(name).is_some() {
            return None;
        }
        let who = self.find(name);
        self.save.people.insert(p, who);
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
        self.identity.confirmed = false;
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
        if !pair && self.identity.confirmed && owner != Some(self.save.profile) {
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
        let Some(p) = owner.or_else(|| pair.then(|| self.save.available()).flatten()) else {
            return Recognition::Unknown;
        };
        let changed = p != self.save.profile || self.locked();
        if let Some(old) = self.save.people.get(&p)
            && actor.level < old.level
        {
            actor = old.clone();
        }
        let update = self.save.people.get(&p) != Some(&actor);
        if update {
            self.save.people.insert(p, actor);
        }
        if changed {
            self.select(p, true, true);
            Recognition::Changed
        } else {
            if !self.identity.confirmed {
                self.identity.revision += 1;
            }
            self.identity.confirmed = true;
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
        self.save.people.is_empty().then_some((head, status))
    }
}
