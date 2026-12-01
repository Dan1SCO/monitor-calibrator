//! A monitor's settings now against what the kit last left in them, from the change log. Reads only; the put-back is
//! `jobs::Fix::PutSettingsBack`. Log rows are matched on `device_key` (`<monitor id>#<connection>`), never on the
//! system's display number.

use crate::{
    changes::{ChangeLog, Class, Entry, LOG_FILE, Rules, Status, Value},
    ddc::Ddc,
    display::Display,
    naming::DisplayDirs,
};
use std::collections::BTreeMap;

/// One monitor setting that does not hold what the kit left in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    pub code: u8,
    pub label: String,
    /// What the kit last set.
    pub saved: u32,
    /// What the monitor holds now.
    pub now: u32,
    /// The monitor holds what it held before the kit changed it: it went back to its own values.
    pub went_back: bool,
}

/// What the monitor of one screen holds against what the kit left in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorState {
    /// A built-in screen: no monitor settings to compare.
    BuiltIn,
    /// The kit never changed a setting of this monitor, so there is nothing to compare with.
    NothingSaved,
    /// The monitor did not answer (no link, or a switched-off screen); the reason in plain words.
    Unreadable(String),
    /// How many settings were looked at, all as the kit left them.
    Same(usize),
    Different(Vec<Drift>),
}

impl MonitorState {
    pub fn drifted(&self) -> Option<&[Drift]> {
        match self {
            MonitorState::Different(v) => Some(v),
            _ => None,
        }
    }
}

/// What the kit last left in one setting, and the values it held before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub code: u8,
    pub value: u32,
    /// Every value the setting held before a change of the kit's (oldest first).
    pub earlier: Vec<u32>,
}

/// Whether a change-log row belongs to this screen: its connection exactly, or (when no other connected screen
/// shares the monitor id) the same monitor on another connection.
pub fn is_this_screen(device_key: &str, d: &Display, all: &[Display]) -> bool {
    let id = d.monitor_id();
    if device_key == format!("{id}#{}", d.instance) {
        return true;
    }
    all.iter().filter(|x| x.monitor_id() == id).count() == 1
        && device_key.starts_with(&format!("{id}#"))
}

fn code_of(e: &Entry) -> Option<u8> {
    e.key
        .strip_prefix("ddc:0x")
        .and_then(|h| u8::from_str_radix(h, 16).ok())
}

fn rows_of<'a>(
    log: &'a ChangeLog,
    mine: &'a dyn Fn(&str) -> bool,
) -> impl Iterator<Item = &'a Entry> {
    log.entries().iter().filter(move |e| {
        e.class == Class::MonitorDdc
            && !e.preview
            && !e.temporary
            && !e.action_only
            && mine(&e.device_key)
    })
}

/// What the kit last left in each standard setting of this screen, from the log (newest change in effect wins; a
/// change that was put back leaves the value it was put back to). Never the snapshot taken before a change: that
/// holds the values from before the kit touched anything.
pub fn expected(log: &ChangeLog, mine: &dyn Fn(&str) -> bool) -> Vec<Expected> {
    let mut by_code: BTreeMap<u8, Expected> = BTreeMap::new();
    for e in rows_of(log, mine) {
        let Some(code) = code_of(e) else { continue };
        let (Value::Num(before), Value::Num(after)) = (&e.before, &e.after) else {
            continue;
        };
        match e.status {
            Status::Applied => {
                let x = by_code.entry(code).or_insert(Expected {
                    code,
                    value: *after,
                    earlier: vec![],
                });
                x.earlier.push(*before);
                x.value = *after;
            }
            Status::Reverted => {
                if let Some(x) = by_code.get_mut(&code) {
                    x.value = *before;
                }
            }
            // A change that failed or never finished says nothing certain about what the monitor holds.
            Status::Failed | Status::Pending => {}
        }
    }
    by_code.into_values().collect()
}

/// Whether the monitor was told to keep its settings after the kit's last change to them: Some(true) when the
/// newest save in the log is newer than the newest change, Some(false) when it is older or missing, None when the
/// kit never changed a setting of this monitor.
pub fn saved_after_last_change(log: &ChangeLog, mine: &dyn Fn(&str) -> bool) -> Option<bool> {
    let last_change = rows_of(log, mine)
        .filter(|e| code_of(e).is_some() && matches!(e.status, Status::Applied | Status::Reverted))
        .map(|e| e.id)
        .max()?;
    let last_save = log
        .entries()
        .iter()
        .filter(|e| {
            e.class == Class::MonitorDdc
                && e.action_only
                && e.status == Status::Applied
                && mine(&e.device_key)
        })
        .map(|e| e.id)
        .max();
    Some(last_save.is_some_and(|s| s > last_change))
}

/// Read these standard settings from the monitor now (read-only). A code the monitor does not answer for is left out.
pub fn read_now(d: &Display, codes: &[u8]) -> anyhow::Result<BTreeMap<u8, u32>> {
    let mut ddc = Ddc::open(d)?;
    Ok(codes
        .iter()
        .filter_map(|c| ddc.read(*c).ok().map(|v| (*c, v.cur)))
        .collect())
}

/// The codes of `baseline` that now read differently. Only the codes that answered before are read, so it is quick; it
/// is a hint, not proof: one code can read the same whether a setting is on or off, and another can move on its own.
pub fn sweep_hint(d: &Display, baseline: &BTreeMap<u8, (u32, u32)>) -> Vec<u8> {
    if baseline.is_empty() || d.built_in {
        return Vec::new();
    }
    let codes: Vec<u8> = baseline.keys().copied().collect();
    let Ok(now) = read_now(d, &codes) else {
        return Vec::new();
    };
    baseline
        .iter()
        .filter(|(c, (cur, _))| {
            !crate::ddc::ALLOWED_WRITES.contains(c) && now.get(c).is_some_and(|v| v != cur)
        })
        .map(|(c, _)| *c)
        .collect()
}

/// Compare one screen's monitor with what the kit last left in it. `dirs` is the screen's folder on the stick.
pub fn check(d: &Display, all: &[Display], dirs: &DisplayDirs, rules: &Rules) -> MonitorState {
    if d.built_in {
        return MonitorState::BuiltIn;
    }
    // Opened only to look: a log that cannot be read is not copied aside or written here.
    let Some(log) = ChangeLog::peek(&dirs.backups().join(LOG_FILE)) else {
        return MonitorState::NothingSaved;
    };
    let mine = |k: &str| is_this_screen(k, d, all);
    let wanted = expected(&log, &mine);
    if wanted.is_empty() {
        return MonitorState::NothingSaved;
    }
    let codes: Vec<u8> = wanted.iter().map(|x| x.code).collect();
    let now = match read_now(d, &codes) {
        Ok(n) if !n.is_empty() => n,
        Ok(_) => {
            return MonitorState::Unreadable("the monitor did not answer".to_string());
        }
        Err(e) => return MonitorState::Unreadable(format!("{e:#}")),
    };
    let mut different = Vec::new();
    let mut looked = 0;
    for x in &wanted {
        let Some(&v) = now.get(&x.code) else { continue };
        looked += 1;
        if v != x.value {
            different.push(Drift {
                code: x.code,
                label: rules.ddc_label(x.code),
                saved: x.value,
                now: v,
                went_back: x.earlier.contains(&v),
            });
        }
    }
    if different.is_empty() {
        MonitorState::Same(looked)
    } else {
        MonitorState::Different(different)
    }
}
