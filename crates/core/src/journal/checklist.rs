//! Live map rows belong to a single visit and never leave the daemon.
use super::{Item, Journal};

const UNDO_MS: u64 = 5_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapChecklist {
    pub area: String,
    pub profile: u8,
    pub save_error: bool,
    pub rows: Vec<ChecklistRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecklistRow {
    pub label: String,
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
}

struct Row {
    key: String,
    token: ChecklistToken,
    undo: Option<Undo>,
}

struct Undo {
    deadline: u64,
    was_pending: bool,
    pending_at: Option<u64>,
}

impl ActiveRows {
    pub(super) fn enter(&mut self, rewards: &[Item]) {
        debug_assert!(self.rows.is_empty());
        for item in rewards {
            self.serial += 1;
            self.rows.push(Row {
                key: item.key.clone(),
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
    #[cfg(windows)]
    pub fn current_area_is(&self, area: &str) -> bool {
        !area.is_empty() && self.area == area
    }

    pub fn invalidate_checklist(&mut self) {
        // Clearing the route, switching profiles and resetting the session
        // invalidate all rows; the serial survives even a same-map re-entry.
        self.checklist.rows.clear();
    }

    pub fn checklist(&self, now: u64) -> Option<MapChecklist> {
        let mut rows = Vec::new();
        for row in &self.checklist.rows {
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
                token: row.token.clone(),
                done,
            });
        }
        (!rows.is_empty()).then(|| MapChecklist {
            area: self.area.clone(),
            profile: self.save.profile,
            save_error: self.save_error,
            rows,
        })
    }

    pub fn checklist_click(&mut self, token: ChecklistToken, now: u64) -> bool {
        let Some(i) = self
            .checklist
            .rows
            .iter()
            .position(|row| row.token == token)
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
