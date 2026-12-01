//! Each screen's history on the stick (`Displays/<Name>/History.json`): what was checked, when, and how it came out.
//! The re-check reminders shown when the kit opens are worked out from it (`data/reminders.toml`); nothing runs in the
//! background.

use crate::{
    data::read_toml,
    naming::DisplayDirs,
    paths, uniformity,
    validate::{SelfCheck, Validation},
};
use anyhow::{Context, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `check` (a calibration and its pass or fail), `evenness`, `meter` or `fine-tune`.
    pub kind: String,
    /// The target's name, for example "Dark room".
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub panel_tech: String,
    #[serde(default)]
    pub observer: String,
    #[serde(default)]
    pub correction: String,
    #[serde(default)]
    pub white_xy: Option<[f64; 2]>,
    #[serde(default)]
    pub nits: Option<f64>,
    #[serde(default)]
    pub validation: Option<Validation>,
    #[serde(default)]
    pub evenness: Option<uniformity::Summary>,
    #[serde(default)]
    pub meter: Option<SelfCheck>,
}

impl Entry {
    pub fn new(kind: &str) -> Entry {
        Entry {
            date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            kind: kind.to_string(),
            target: String::new(),
            panel_tech: String::new(),
            observer: String::new(),
            correction: String::new(),
            white_xy: None,
            nits: None,
            validation: None,
            evenness: None,
            meter: None,
        }
    }

    fn day(&self) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(&self.date, "%Y-%m-%d").ok()
    }
}

fn file(dirs: &DisplayDirs) -> PathBuf {
    dirs.root.join("History.json")
}

pub fn load(dirs: &DisplayDirs) -> Vec<Entry> {
    fs::read_to_string(file(dirs))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Add one entry. The file is rewritten whole; an unreadable old file is kept beside it rather than lost.
pub fn append(dirs: &DisplayDirs, e: Entry) -> Result<()> {
    let f = file(dirs);
    let mut all: Vec<Entry> = match fs::read_to_string(&f) {
        Ok(t) => match serde_json::from_str(&t) {
            Ok(v) => v,
            Err(_) => {
                let mut bad = f.clone();
                bad.set_file_name("History (unreadable).json");
                if !bad.exists() {
                    fs::copy(&f, &bad)?;
                }
                vec![]
            }
        },
        Err(_) => vec![],
    };
    all.push(e);
    fs::create_dir_all(&dirs.root)?;
    fs::write(&f, serde_json::to_string_pretty(&all)?)
        .with_context(|| format!("cannot write {}", f.display()))
}

/// The newest entry of a kind.
pub fn last<'a>(all: &'a [Entry], kind: &str) -> Option<&'a Entry> {
    all.iter().rev().find(|e| e.kind == kind)
}

/// A line comparing this check with the last one in `all` (the history before it was added), for the report.
pub fn drift_line(all: &[Entry], now: &Entry) -> Option<String> {
    let prev = last(all, "check")?;
    let (a, b) = (prev.white_xy?, now.white_xy?);
    let duv = crate::solve::uv_distance(crate::solve::uv_from_xy(a), crate::solve::uv_from_xy(b));
    let mut s = format!("since {}: white moved {duv:.4} du'v'", prev.date);
    if let (Some(x), Some(y)) = (prev.nits, now.nits) {
        s.push_str(&format!(", brightness {x:.0} to {y:.0} cd/m2"));
    }
    Some(s)
}

// ---- reminders --------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct ReminderRules {
    pub default_days: i64,
    pub uniformity_days: i64,
    pub meter_days: i64,
    #[serde(default)]
    pub days_by_tech: BTreeMap<String, i64>,
}

pub fn reminder_rules() -> Result<ReminderRules> {
    read_toml(&paths::data_dir().join("reminders.toml"))
}

/// One screen that is due a check.
#[derive(Debug, Clone)]
pub struct Reminder {
    /// The screen's friendly name (its folder).
    pub name: String,
    /// `check`, `evenness` or `meter`: the text key is `reminder_<kind>`.
    pub kind: &'static str,
    /// Days since the last one; None when there never was one.
    pub days: Option<i64>,
}

/// What is due for one screen's history on `today`. A screen with no history at all is not nagged (it has never been
/// calibrated with this stick).
pub fn due(name: &str, all: &[Entry], rules: &ReminderRules, today: NaiveDate) -> Vec<Reminder> {
    let mut v = vec![];
    if all.is_empty() {
        return v;
    }
    let tech = all
        .iter()
        .rev()
        .find(|e| !e.panel_tech.is_empty())
        .map(|e| e.panel_tech.as_str())
        .unwrap_or("");
    let check_days = rules
        .days_by_tech
        .get(tech)
        .copied()
        .unwrap_or(rules.default_days);
    // A check counts when the screen passed it; a fail is a reason to look again, so it does not reset the clock.
    let last_pass = all
        .iter()
        .filter(|e| e.kind == "check" && e.validation.as_ref().is_none_or(|v| v.pass))
        .filter_map(Entry::day)
        .max();
    let since = |d: Option<NaiveDate>| d.map(|d| (today - d).num_days());
    let s = since(last_pass);
    if s.is_none_or(|d| d >= check_days) {
        v.push(Reminder {
            name: name.to_string(),
            kind: "check",
            days: s,
        });
    }
    let last_even = all
        .iter()
        .filter(|e| e.kind == "evenness")
        .filter_map(Entry::day)
        .max();
    if let Some(d) = since(last_even)
        && d >= rules.uniformity_days
    {
        v.push(Reminder {
            name: name.to_string(),
            kind: "evenness",
            days: Some(d),
        });
    }
    v
}

/// Is the colorimeter self-check due on a screen with this history?
pub fn meter_due(all: &[Entry], rules: &ReminderRules, today: NaiveDate) -> bool {
    all.iter()
        .filter(|e| e.kind == "meter")
        .filter_map(Entry::day)
        .max()
        .is_none_or(|d| (today - d).num_days() >= rules.meter_days)
}

/// Every screen on the stick that is due something, read from `Displays/*/History.json`.
pub fn all_due(today: NaiveDate) -> Vec<Reminder> {
    let Ok(rules) = reminder_rules() else {
        return vec![];
    };
    let Ok(rd) = fs::read_dir(paths::displays_dir()) else {
        return vec![];
    };
    let mut out = vec![];
    let mut dirs: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).collect();
    dirs.sort_by_key(|e| e.file_name());
    for e in dirs {
        let name = e.file_name().to_string_lossy().to_string();
        if matches!(name.as_str(), "Visits" | "References") {
            continue;
        }
        let d = DisplayDirs { root: e.path() };
        out.extend(due(&name, &load(&d), &rules, today));
    }
    out
}
