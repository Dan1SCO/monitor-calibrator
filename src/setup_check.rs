//! "Check my setup": a read-only look at whether each screen still has its calibration loaded, runs at its best refresh
//! rate and (Windows) has the calibration loader on, and on a Mac how the computer is set up for a measurement. What
//! counts as loaded is Argyll's own read-back (`dispwin -V -L`); the phrases, the Mac checks and the chips with the
//! no-op bug are in `data/setup-check.toml`. Nothing here changes anything.

use crate::{argyll, data::read_toml, display::Display, loader, paths, profile};
use anyhow::Result;
use serde::Deserialize;
use std::process::Command;

#[derive(Debug, Clone, Deserialize)]
pub struct Verify {
    pub loaded: String,
    pub not_loaded: String,
    pub no_curves: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NoOp {
    pub chips: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MacCheck {
    pub id: String,
    pub command: Vec<String>,
    pub ok_equals: Option<String>,
    pub ok_contains: Option<String>,
    pub bad_equals: Option<String>,
    pub bad_contains: Option<String>,
    #[serde(default)]
    pub missing_means_ok: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub mac_reminders: Vec<String>,
    pub mac_warmup_minutes: u32,
    pub verify: Verify,
    pub no_op_bug: NoOp,
    #[serde(default)]
    pub mac_check: Vec<MacCheck>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("setup-check.toml"))
}

/// What the read-back said about one screen's curves.
#[derive(Debug, Clone, PartialEq)]
pub enum Curves {
    /// The installed profile's curves are what is loaded (the tool's own percentage of difference).
    Loaded(f64),
    /// The screen shows something else: the calibration was lost (a sleep, another program, a restart).
    NotLoaded,
    /// The installed profile carries no curves, so there is nothing to load.
    NoCurves,
    /// The tool could not say (no profile installed, not the same screen, the tool missing): the last line it gave.
    Unknown(String),
}

/// The one place the read-back is built. `-V` is always there: without it `-L` would load the curves instead of
/// reading them.
pub fn verify_args(argyll_no: u32) -> Vec<String> {
    vec![format!("-d{argyll_no}"), "-V".into(), "-L".into()]
}

/// Read the verification text of `dispwin -V -L`.
pub fn parse_verify(v: &Verify, lines: &[String]) -> Curves {
    let has = |p: &str| lines.iter().any(|l| l.contains(p));
    if has(&v.not_loaded) {
        Curves::NotLoaded
    } else if has(&v.no_curves) {
        Curves::NoCurves
    } else if has(&v.loaded) {
        let pct = lines
            .iter()
            .find_map(|l| {
                let at = l.find("discrepancy")?;
                l[at + "discrepancy".len()..]
                    .trim_start()
                    .split('%')
                    .next()?
                    .trim()
                    .parse()
                    .ok()
            })
            .unwrap_or(0.0);
        Curves::Loaded(pct)
    } else {
        Curves::Unknown(lines.last().cloned().unwrap_or_default())
    }
}

pub fn read_curves(cfg: &Config, argyll_no: u32) -> Curves {
    match argyll::run("dispwin", &verify_args(argyll_no), 0, |_| {}) {
        Ok(r) => parse_verify(&cfg.verify, &r.lines),
        Err(e) => Curves::Unknown(format!("{e:#}")),
    }
}

/// The good, the bad and the unknown of one Mac check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Ok,
    Problem,
    Unknown,
}

fn judge(c: &MacCheck, out: &str) -> Mark {
    let t = out.trim();
    let hit = |eq: &Option<String>, has: &Option<String>| {
        eq.as_deref().is_some_and(|e| t == e) || has.as_deref().is_some_and(|h| t.contains(h))
    };
    if hit(&c.bad_equals, &c.bad_contains) {
        Mark::Problem
    } else if hit(&c.ok_equals, &c.ok_contains) {
        Mark::Ok
    } else {
        Mark::Unknown
    }
}

/// Run the Mac checks. On any other system there are none. A command that fails is "cannot tell", except a missing key
/// where the data file says that means Apple's default.
pub fn mac_checks(cfg: &Config) -> Vec<(String, Mark)> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    cfg.mac_check
        .iter()
        .map(|c| {
            let mark = match c.command.split_first() {
                Some((exe, args)) => match Command::new(exe).args(args).output() {
                    Ok(o) if o.status.success() => judge(c, &String::from_utf8_lossy(&o.stdout)),
                    Ok(o) => {
                        let err = String::from_utf8_lossy(&o.stderr);
                        if c.missing_means_ok
                            && (err.contains("does not exist") || err.contains("Could not find"))
                        {
                            Mark::Ok
                        } else {
                            Mark::Unknown
                        }
                    }
                    Err(_) => Mark::Unknown,
                },
                None => Mark::Unknown,
            };
            (c.id.clone(), mark)
        })
        .collect()
}

/// The computer's chip as the system words it ("Apple M5 Max"); empty off a Mac.
pub fn chip() -> String {
    if !cfg!(target_os = "macos") {
        return String::new();
    }
    Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

impl Config {
    /// Whether loading a calibration curve is known to do nothing on this chip (the name of the computer or its chip).
    pub fn no_op_chip(&self, computer: &str, chip: &str) -> bool {
        self.no_op_bug
            .chips
            .iter()
            .any(|c| computer.contains(c.as_str()) || chip.contains(c.as_str()))
    }
}

/// One screen's row of the check.
#[derive(Debug, Clone)]
pub struct ScreenRow {
    pub name: String,
    pub curves: Curves,
    /// The profile the system uses for it now (its file name), when it has one.
    pub profile: Option<String>,
    pub refresh_hz: f64,
    pub best_hz: f64,
    pub refresh_low: bool,
    /// Loading curves does nothing on this chip, so a "loaded" answer is not proof.
    pub no_op_chip: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub screens: Vec<ScreenRow>,
    /// Windows: the calibration loader. None when it cannot be read (or on a Mac).
    pub loader: Option<bool>,
    pub mac: Vec<(String, Mark)>,
    pub mac_reminders: Vec<String>,
}

impl Report {
    /// Nothing needs attention.
    pub fn all_good(&self) -> bool {
        self.loader != Some(false)
            && self.mac.iter().all(|(_, m)| *m != Mark::Problem)
            && self
                .screens
                .iter()
                .all(|s| matches!(s.curves, Curves::Loaded(_) | Curves::NoCurves) && !s.refresh_low)
    }
}

/// Look at every screen. `names` are the friendly names (same order as `displays`); `argyll_nos` the colour tool's
/// number for each, when it knows the screen.
pub fn check(
    cfg: &Config,
    displays: &[Display],
    names: &[String],
    argyll_nos: &[Option<u32>],
) -> Report {
    let chip = chip();
    let screens = displays
        .iter()
        .enumerate()
        .map(|(i, d)| ScreenRow {
            name: names.get(i).cloned().unwrap_or_else(|| d.name.clone()),
            curves: match argyll_nos.get(i).copied().flatten() {
                Some(n) => read_curves(cfg, n),
                None => Curves::Unknown("the colour tools do not list this screen".into()),
            },
            profile: profile::current(d)
                .ok()
                .flatten()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
            refresh_hz: d.refresh_hz,
            best_hz: d.max_refresh_hz,
            refresh_low: d.refresh_low(),
            no_op_chip: cfg!(target_os = "macos") && cfg.no_op_chip(&d.computer, &chip),
        })
        .collect();
    Report {
        screens,
        loader: loader::state(),
        mac: mac_checks(cfg),
        mac_reminders: if cfg!(target_os = "macos") {
            cfg.mac_reminders.clone()
        } else {
            Vec::new()
        },
    }
}

/// Look at the screens that are connected now (the `check-setup` command and the welcome screen's button).
pub fn check_connected(cfg: &Config) -> Result<Report> {
    let displays = crate::display::list()?;
    let listed = argyll::list_displays().unwrap_or_default();
    let nos: Vec<Option<u32>> = displays
        .iter()
        .map(|d| argyll::match_display(&listed, d))
        .collect();
    let names: Vec<String> = displays.iter().map(|d| d.name.clone()).collect();
    Ok(check(cfg, &displays, &names, &nos))
}
