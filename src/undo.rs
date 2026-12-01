//! Undo, built on the change log (`changes.rs`). There is no accidental undo:
//!
//! - "Undo all" is not a primary button. It opens a sheet that lists exactly what goes back, and the sheet's confirm
//!   must be held for [`crate::changes::UndoRules::confirm_hold_ms`] ([`Deliberate`]).
//! - Every row has its own small "Put back"; linked changes go back together, and the sheet says so.
//! - "Something looks wrong?" lists the latest changes newest first, each with a before/after preview toggle.
//! - A row that was put back stays in the list, struck through, with "Redo".
//! - At start-up, a visit that ended in the middle of a change is offered a put-back ([`pending`]).

use crate::{
    changes::{ChangeLog, Class, Entry, LOG_FILE, Rules, Status},
    data::Texts,
    paths,
};
use std::{fs, path::PathBuf};

/// Which rows an undo sheet starts from. Linked rows are added by the sheet.
#[derive(Debug, Clone)]
pub enum Scope {
    /// Everything still in effect.
    All,
    /// Only these log rows (the row's own "Put back").
    Rows(Vec<u64>),
    /// Every change of one kind (for example only the colour profile), of one screen, made in one visit. Earlier
    /// visits and other screens are never touched by it.
    Visit {
        visit: String,
        device: String,
        class: Option<Class>,
    },
    /// The changes of a visit that ended mid-way, and temporary ones never switched back.
    Unfinished,
}

#[derive(Debug, Clone)]
pub struct SheetRow {
    pub id: u64,
    pub device: String,
    pub label: String,
    /// What it is now (the change's "after").
    pub now: String,
    /// What it goes back to.
    pub back_to: String,
    /// Part of a linked group.
    pub linked: bool,
    /// Pulled in only because it is linked to a row that was asked for.
    pub pulled_in: bool,
}

/// The sheet that lists exactly what goes back.
#[derive(Debug, Clone, Default)]
pub struct UndoSheet {
    pub rows: Vec<SheetRow>,
    /// Some rows are there only because they are linked; the sheet says so.
    pub linked_note: bool,
    /// Some rows are monitor settings: they are put back and the monitor is told to keep them too; the sheet says so.
    pub keeps_note: bool,
}

fn in_effect(e: &Entry) -> bool {
    !e.preview && !e.action_only && matches!(e.status, Status::Applied | Status::Pending)
}

impl UndoSheet {
    pub fn build(log: &ChangeLog, scope: &Scope, t: &Texts) -> UndoSheet {
        let unfinished: Vec<u64> = log.unfinished().iter().map(|e| e.id).collect();
        let asked = |e: &Entry| match scope {
            Scope::All => true,
            Scope::Rows(ids) => ids.contains(&e.id),
            Scope::Visit {
                visit,
                device,
                class,
            } => {
                crate::changes::visit_of(&e.session) == visit
                    && e.device_key == *device
                    && class.is_none_or(|c| e.class == c)
            }
            Scope::Unfinished => unfinished.contains(&e.id),
        };
        let mut chosen: Vec<&Entry> = log
            .entries()
            .iter()
            .filter(|e| in_effect(e) && asked(e))
            .collect();
        // A linked row comes along only from the same screen and the same visit: a group name that an earlier visit
        // used too (older logs share one name) never pulls that visit's changes in.
        let pulled: Vec<&Entry> = log
            .entries()
            .iter()
            .filter(|e| in_effect(e) && !chosen.iter().any(|c| c.id == e.id))
            .filter(|e| {
                e.group.is_some()
                    && chosen.iter().any(|c| {
                        c.group == e.group
                            && c.device_key == e.device_key
                            && crate::changes::visit_of(&c.session)
                                == crate::changes::visit_of(&e.session)
                    })
            })
            .collect();
        let pulled_ids: Vec<u64> = pulled.iter().map(|e| e.id).collect();
        chosen.extend(pulled);
        let keeps_note = chosen.iter().any(|e| e.class == Class::MonitorDdc);
        // Newest first: that is the order they go back in.
        chosen.sort_by_key(|e| std::cmp::Reverse(e.id));
        let rows: Vec<SheetRow> = chosen
            .iter()
            .map(|e| SheetRow {
                id: e.id,
                device: e.device_name.clone(),
                label: e.label.clone(),
                now: e.after.show(t),
                back_to: e.before.show(t),
                linked: e.group.is_some(),
                pulled_in: pulled_ids.contains(&e.id),
            })
            .collect();
        UndoSheet {
            linked_note: rows.iter().any(|r| r.pulled_in),
            keeps_note,
            rows,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The person confirmed the sheet, deliberately.
    pub fn confirm(&self, _held: Deliberate) -> UndoPlan {
        UndoPlan {
            ids: self.rows.iter().map(|r| r.id).collect(),
        }
    }
}

/// Proof that the confirm button was held long enough. Only [`Deliberate::held`] makes one.
#[derive(Debug)]
pub struct Deliberate(());

impl Deliberate {
    pub fn held(held_ms: u32, rules: &Rules) -> Option<Deliberate> {
        (held_ms >= rules.undo().confirm_hold_ms).then_some(Deliberate(()))
    }
}

/// The rows to put back, in the order they were listed (newest first).
#[derive(Debug, Clone)]
pub struct UndoPlan {
    pub ids: Vec<u64>,
}

/// One line of "Something looks wrong?": a recent change, newest first.
#[derive(Debug, Clone)]
pub struct RecentRow {
    pub id: u64,
    pub at: String,
    pub device: String,
    pub label: String,
    pub before: String,
    pub after: String,
    /// Put back: shown struck through, with "Redo".
    pub reverted: bool,
    pub failed: bool,
    pub note: Option<String>,
}

pub fn recent(log: &ChangeLog, rules: &Rules, t: &Texts) -> Vec<RecentRow> {
    // The monitor's save is a device action with nothing to put back: it is in the log, not in this list.
    let mut rows: Vec<&Entry> = log
        .entries()
        .iter()
        .filter(|e| !e.preview && !e.action_only)
        .collect();
    rows.sort_by_key(|e| std::cmp::Reverse(e.id));
    rows.into_iter()
        .take(rules.undo().recent_count)
        .map(|e| RecentRow {
            id: e.id,
            at: e.at.clone(),
            device: e.device_name.clone(),
            label: e.label.clone(),
            before: e.before.show(t),
            after: e.after.show(t),
            reverted: e.status == Status::Reverted,
            failed: e.status == Status::Failed,
            note: e.note.clone(),
        })
        .collect()
}

/// A screen whose log shows a visit that ended in the middle of a change.
#[derive(Debug, Clone)]
pub struct Pending {
    pub log_path: PathBuf,
    pub device_key: String,
    pub device_name: String,
    pub ids: Vec<u64>,
    pub labels: Vec<String>,
    /// A before/after preview that was left showing "before": offered as putting "how it is now" back.
    pub preview: Option<u64>,
}

/// Every screen with changes to offer a put-back for, found in the logs under `Displays/`. A log that holds the rows
/// of more than one screen gives one entry for each, so a put-back never goes through another screen's display.
pub fn pending() -> Vec<Pending> {
    let Ok(rd) = fs::read_dir(paths::displays_dir()) else {
        return vec![];
    };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut out = Vec::new();
    for path in dirs.into_iter().filter_map(|d| {
        let path = d.join("Backups").join(LOG_FILE);
        path.is_file().then_some(path)
    }) {
        let log = ChangeLog::open(&path);
        let list = log.unfinished();
        let mut keys: Vec<&String> = list.iter().map(|e| &e.device_key).collect();
        let left = log.previewing().and_then(|id| log.get(id));
        if let Some(e) = left {
            keys.push(&e.device_key);
        }
        keys.sort();
        keys.dedup();
        for key in keys {
            let mine: Vec<&&Entry> = list.iter().filter(|e| e.device_key == *key).collect();
            let name = mine
                .first()
                .map(|e| e.device_name.clone())
                .or_else(|| left.map(|e| e.device_name.clone()))
                .unwrap_or_default();
            out.push(Pending {
                device_key: key.clone(),
                device_name: name,
                ids: mine.iter().map(|e| e.id).collect(),
                labels: mine.iter().map(|e| e.label.clone()).collect(),
                preview: left.filter(|e| e.device_key == *key).map(|e| e.id),
                log_path: path.clone(),
            });
        }
    }
    out
}
