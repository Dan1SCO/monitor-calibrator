//! The power test: read everything before the monitor is switched off, read again after, call each setting kept or lost
//! and learn the result per screen key in `Displays/persist.json`. Reads only. The program cannot see a power cycle, so
//! the person says how they tested and the verdict names it.

use crate::{
    changes::{ChangeLog, Keeper, LOG_FILE, Value, now_text},
    data::Texts,
    drift, loader,
    naming::{DisplayDirs, Naming},
    persist::{self, Learned, Pending, Reading, Store, Verdict},
    profile,
    setup_check::{self, Curves, Screen},
};
use anyhow::{Context, Result};

/// Which half of the test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// Read everything and keep it on disk; the monitor is switched off next.
    Before,
    /// Read again and judge. `how` is what the person did (`monitor_off` or `restart`).
    After { how: String },
}

/// One setting's verdict.
#[derive(Debug, Clone)]
pub struct Row {
    pub label: String,
    pub kept_by: Keeper,
    pub before: String,
    pub now: String,
    pub verdict: Verdict,
}

#[derive(Debug, Clone)]
pub enum Kind {
    /// The first half is done: this many settings were read and kept on disk.
    Started {
        settings: usize,
        /// The monitor had been told to keep its settings before this reading (None: the kit never changed it).
        saved_before: Option<bool>,
    },
    /// The second half: a verdict per setting.
    Verdict {
        rows: Vec<Row>,
        /// The monitor lost settings although it had been told to keep them.
        forgets: bool,
        /// The monitor lost settings it had not been told to keep: send the save command and test again.
        unsaved: bool,
        /// What held: `ddc_save` (after a save) or `auto` (by itself), when the monitor lost nothing.
        worked: Option<String>,
        /// Codes outside the standard list that read differently after the switch-off: a hint, not proof.
        hints: Vec<u8>,
    },
    /// The second half, but no first half was recorded for this screen.
    NothingPending,
    /// The screen could not be read (not connected now, no answer).
    Unreadable(String),
}

#[derive(Debug, Clone)]
pub struct ScreenDone {
    pub key: String,
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Clone)]
pub struct Done {
    pub phase: Phase,
    pub screens: Vec<ScreenDone>,
}

/// Every setting of one screen that the test judges: the monitor's standard settings (read-only), whether the
/// calibration is on the screen, the refresh rate, the loader and the colour profile in use.
pub fn read_all(s: &Screen) -> Vec<Reading> {
    let mut out = Vec::new();
    let d = &s.display;
    let rules = crate::changes::Rules::load();
    if !d.built_in
        && let Ok(cfg) = persist::config()
        && let Ok(map) = drift::read_now(d, &cfg.power_test.ddc_codes)
    {
        for (code, v) in map {
            out.push(Reading {
                key: format!("ddc:0x{code:02X}"),
                label: rules.ddc_label(code),
                kept_by: Keeper::Monitor,
                value: Value::Num(v),
            });
        }
    }
    if let (Some(n), Ok(cfg)) = (s.argyll_no, setup_check::config()) {
        match setup_check::read_curves(&cfg, n) {
            Curves::Loaded(_) | Curves::NoCurves => out.push(Reading {
                key: "curves".into(),
                label: "Calibration on the screen".into(),
                kept_by: Keeper::Computer,
                value: Value::Switch(true),
            }),
            Curves::NotLoaded => out.push(Reading {
                key: "curves".into(),
                label: "Calibration on the screen".into(),
                kept_by: Keeper::Computer,
                value: Value::Switch(false),
            }),
            Curves::Unknown(_) => {}
        }
    }
    if d.refresh_hz > 0.0 {
        out.push(Reading {
            key: "refresh".into(),
            label: "Refresh rate".into(),
            kept_by: Keeper::Computer,
            value: Value::Num(d.refresh_hz.round() as u32),
        });
    }
    if let Some(on) = loader::state() {
        out.push(Reading {
            key: "loader".into(),
            label: "Windows calibration loader".into(),
            kept_by: Keeper::Computer,
            value: Value::Switch(on),
        });
    }
    if let Ok(Some(p)) = profile::current(d)
        && let Some(n) = p.file_name()
    {
        out.push(Reading {
            key: "profile".into(),
            label: "Colour profile".into(),
            kept_by: Keeper::Computer,
            value: Value::Text(n.to_string_lossy().into_owned()),
        });
    }
    out
}

/// Judge one setting: the same value is kept, another is lost, and a setting that cannot be read now is unknown.
fn judge(before: &Reading, now: &[Reading], t: &Texts) -> Row {
    let found = now.iter().find(|r| r.key == before.key);
    let (verdict, shown) = match found {
        Some(r) if r.value == before.value => (Verdict::Kept, r.value.show(t)),
        Some(r) => (Verdict::Lost, r.value.show(t)),
        None => (Verdict::Unknown, String::new()),
    };
    Row {
        label: before.label.clone(),
        kept_by: before.kept_by,
        before: before.value.show(t),
        now: shown,
        verdict,
    }
}

/// Run one half of the test for these screens (found again by their keys: a monitor that was switched off and on
/// may be listed under another display number). Saves what it learned.
pub fn run(screens: &[Screen], phase: Phase) -> Result<Done> {
    let naming = Naming::load();
    let texts = Texts::load().unwrap_or_else(|_| Texts::empty());
    let fresh = setup_check::refresh(screens);
    let mut store = Store::load();
    let mut done = Vec::new();
    for (s, present) in &fresh.screens {
        let kind = if !*present {
            Kind::Unreadable("this screen is not connected now".to_string())
        } else {
            let now = read_all(s);
            let learned = store.screens.entry(s.key.clone()).or_default();
            learned.name.clone_from(&s.name);
            match &phase {
                Phase::Before => {
                    let dirs = DisplayDirs::new(&naming, &s.name);
                    let mine = |k: &str| drift::is_this_screen(k, &s.display, &fresh.all);
                    let saved_before = ChangeLog::peek(&dirs.backups().join(LOG_FILE))
                        .and_then(|log| drift::saved_after_last_change(&log, &mine));
                    let settings = now.len();
                    learned.pending = Some(Pending {
                        started: now_text(),
                        saved_before: saved_before.unwrap_or(false),
                        readings: now,
                        sweep: persist::sweep(&s.display),
                    });
                    Kind::Started {
                        settings,
                        saved_before,
                    }
                }
                Phase::After { how } => match learned.pending.take() {
                    None => Kind::NothingPending,
                    Some(p) => learn(learned, &p, &now, how, &texts, persist::sweep(&s.display)),
                },
            }
        };
        done.push(ScreenDone {
            key: s.key.clone(),
            name: s.name.clone(),
            kind,
        });
    }
    store.save().context("the result could not be kept")?;
    Ok(Done {
        phase,
        screens: done,
    })
}

/// Judge every setting that was read before, and remember what the monitor did.
fn learn(
    l: &mut Learned,
    p: &Pending,
    now: &[Reading],
    how: &str,
    t: &Texts,
    sweep: std::collections::BTreeMap<u8, (u32, u32)>,
) -> Kind {
    let hints: Vec<u8> = p
        .sweep
        .iter()
        .filter(|(c, (cur, _))| {
            !crate::ddc::ALLOWED_WRITES.contains(c) && sweep.get(c).is_some_and(|(v, _)| v != cur)
        })
        .map(|(c, _)| *c)
        .collect();
    l.sweep = sweep;
    let rows: Vec<Row> = p.readings.iter().map(|b| judge(b, now, t)).collect();
    let monitor: Vec<&Row> = rows
        .iter()
        .filter(|r| r.kept_by == Keeper::Monitor)
        .collect();
    let lost = monitor.iter().any(|r| r.verdict == Verdict::Lost);
    let forgets = lost && p.saved_before;
    let unsaved = lost && !p.saved_before;
    let worked = (!monitor.is_empty() && !lost).then(|| {
        if p.saved_before {
            persist::DDC_SAVE.to_string()
        } else {
            "auto".to_string()
        }
    });
    l.tested = Some(now_text());
    l.how = Some(how.to_string());
    // A monitor that lost settings it had not been told to keep says nothing about the save command, so an earlier
    // "forgets" finding is not changed by it.
    if !unsaved {
        l.forgets = forgets;
        l.worked.clone_from(&worked);
    }
    l.results = p
        .readings
        .iter()
        .zip(&rows)
        .map(|(r, row)| (r.key.clone(), row.verdict))
        .collect();
    Kind::Verdict {
        rows,
        forgets,
        unsaved,
        worked,
        hints,
    }
}
