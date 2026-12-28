//! Live map rows belong to a single visit and never leave the daemon.
use super::{Item, Journal, OverlayPriorities, Priority};

const UNDO_MS: u64 = 5_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapChecklist {
    pub client: Option<u32>,
    pub area: String,
    pub profile: u16,
    pub name: String,
    pub save_error: bool,
    pub rows: Vec<ChecklistRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecklistRow {
    pub label: String,
    pub priority: Priority,
    pub token: ChecklistToken,
    pub done: bool,
}

/// Opaque, single-use handle for a specific row revision. Neither the frontend
/// nor the local command port can manufacture one from a reward name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecklistToken(u64);

#[derive(Default)]
pub(super) struct ActiveRows {
    serial: u64,
    rows: Vec<Row>,
    priorities: OverlayPriorities,
}

struct Row {
    key: String,
    priority: Priority,
    token: ChecklistToken,
    undo: Option<Undo>,
}

struct Undo {
    deadline: u64,
    was_pending: bool,
    pending_at: Option<u64>,
}

impl ActiveRows {
    pub(super) fn enter(&mut self, id: &str, rewards: &[Item]) {
        debug_assert!(self.rows.is_empty());
        for item in rewards {
            // Some zones reuse their displayed name during incompatible
            // campaign phases. Filter before creating any clickable handle.
            if let Some(ids) = &item.overlay_ids
                && !ids.iter().any(|expected| expected == id)
            {
                continue;
            }
            self.serial += 1;
            self.rows.push(Row {
                key: item.key.clone(),
                priority: item.priority,
                token: ChecklistToken(self.serial),
                undo: None,
            });
        }
    }

    // Any manual edit invalidates the corresponding click and its undo,
    // including a change back to an identical status in the workbench.
    pub(super) fn edited(&mut self, key: &str) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.key == key) {
            self.serial += 1;
            row.token = ChecklistToken(self.serial);
            row.undo = None;
        }
    }
}

impl Journal {
    // Toggling a group can move a different row under the cursor. Rotate
    // every handle, even for groups that are still visible, but keep the
    // original deadline for an undo that remains on screen.
    #[cfg(any(test, windows))]
    pub fn configure_checklist(&mut self, priorities: OverlayPriorities) {
        let active = &mut self.checklist;
        active.priorities = priorities;
        for row in &mut active.rows {
            active.serial += 1;
            row.token = ChecklistToken(active.serial);
            if !row.priority.visible(priorities) {
                row.undo = None;
            }
        }
    }

    #[cfg(windows)]
    pub fn filtered_pending(&self) -> usize {
        self.checklist
            .rows
            .iter()
            .filter(|row| {
                !row.priority.visible(self.checklist.priorities)
                    && matches!(self.status(&row.key), "pending" | "unsure")
            })
            .count()
    }

    #[cfg(windows)]
    pub fn unavailable_reason(&self, area: &str) -> Option<&'static str> {
        if area.is_empty() || self.area != area {
            return Some("unrecognized");
        }
        if !self.checklist.rows.is_empty() {
            return None;
        }
        let area = self.atlas.maps.iter().find(|a| a.name == area)?;
        Some(if area.quiet() {
            "quiet"
        } else if area.rewards.is_empty() {
            "unlisted"
        } else {
            "restricted"
        })
    }

    pub fn invalidate_checklist(&mut self) {
        // Clearing the route, switching profiles and resetting the session
        // invalidate all rows; the serial survives even a same-map re-entry.
        self.checklist.rows.clear();
    }

    pub fn checklist(&self, now: u64) -> Option<MapChecklist> {
        let mut rows = Vec::new();
        for row in &self.checklist.rows {
            if !row.priority.visible(self.checklist.priorities) {
                continue;
            }
            let done = match self.status(&row.key) {
                "pending" | "unsure" => false,
                "done" if row.undo.as_ref().is_some_and(|undo| now < undo.deadline) => true,
                _ => continue,
            };
            let (_, item) = self.item(&row.key)?;
            let mut label = item.check.clone();
            if !item.linked.is_empty() {
                let count = item
                    .linked
                    .iter()
                    .filter(|k| self.status(k) == "done")
                    .count();
                label.push_str(&format!(" {count}/{}", item.linked.len()));
            }
            rows.push(ChecklistRow {
                label,
                priority: row.priority,
                token: row.token.clone(),
                done,
            });
        }
        (!rows.is_empty()).then(|| MapChecklist {
            client: None,
            area: self.area.clone(),
            profile: self.save.profile,
            name: self.name().to_owned(),
            save_error: self.save_error,
            rows,
        })
    }

    pub fn checklist_click(&mut self, token: ChecklistToken, now: u64) -> bool {
        let Some(i) =
            self.checklist.rows.iter().position(|row| {
                row.token == token && row.priority.visible(self.checklist.priorities)
            })
        else {
            return false;
        };
        let key = self.checklist.rows[i].key.clone();
        let (status, pending_at, undo) = match self.status(&key) {
            previous @ ("unsure" | "pending") => {
                let undo = Undo {
                    deadline: now + UNDO_MS,
                    was_pending: previous == "pending",
                    pending_at: self
                        .manual
                        .iter()
                        .find(|(k, _)| k == &key)
                        .map(|(_, at)| *at),
                };
                ("done", None, Some(undo))
            }
            "done" => {
                let Some(undo) = self.checklist.rows[i]
                    .undo
                    .take()
                    .filter(|undo| now < undo.deadline)
                else {
                    return false;
                };
                (
                    if undo.was_pending {
                        "pending"
                    } else {
                        "unsure"
                    },
                    undo.pending_at,
                    None,
                )
            }
            _ => return false,
        };
        self.checklist.edited(&key);
        self.checklist.rows[i].undo = undo;
        self.store_mark(&key, status, pending_at);
        true
    }
}
