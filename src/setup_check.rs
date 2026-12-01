//! "Check my setup": a read-only look at whether each screen still has its calibration loaded, runs at its best refresh
//! rate and (Windows) has the calibration loader on, and on a Mac how the computer is set up for a measurement. What
//! counts as loaded is Argyll's own read-back (`dispwin -V -L`); the phrases, the Mac checks and the chips with the
//! no-op bug are in `data/setup-check.toml`. Nothing here changes anything.

use crate::{
    argyll,
    changes::Rules,
    data::{MonitorFile, read_toml},
    display::Display,
    drift::{self, MonitorState},
    loader,
    naming::{DisplayDirs, Naming},
    paths, persist, profile,
};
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

/// A screen with its key, name and colour-tool number kept together. It is found again by `key`, never by the system's
/// display number, which is reissued after a restart.
#[derive(Debug, Clone)]
pub struct Screen {
    pub display: Display,
    pub key: String,
    /// The friendly name people see (and the folder under `Displays/`).
    pub name: String,
    /// The colour tool's number for this screen, matched by position in the same listing.
    pub argyll_no: Option<u32>,
    /// The library brand ("ASUS") and the model's `[persist]` layer, from the monitor data file.
    pub brand: String,
    pub persist: persist::Spec,
}

impl Screen {
    pub fn new(
        d: &Display,
        name: &str,
        argyll_no: Option<u32>,
        file: Option<&MonitorFile>,
        naming: &Naming,
    ) -> Screen {
        Screen {
            display: d.clone(),
            key: naming.screen_key(d),
            name: name.to_string(),
            argyll_no,
            brand: file.map(|m| m.brand.clone()).unwrap_or_default(),
            persist: file.map(|m| m.persist.clone()).unwrap_or_default(),
        }
    }
}

/// Each of `screens` found again by key, with its fresh display and colour-tool number; false when it is not connected.
pub struct Fresh {
    pub screens: Vec<(Screen, bool)>,
    /// Every screen that is connected now.
    pub all: Vec<Display>,
}

pub fn refresh(screens: &[Screen]) -> Fresh {
    let naming = Naming::load();
    let all = crate::display::list().unwrap_or_default();
    let listed = argyll::list_displays().unwrap_or_default();
    let out = screens
        .iter()
        .map(|s| match naming.find(&all, &s.key, &s.display.instance) {
            Some(d) => {
                let no = argyll::match_display(&listed, d).or_else(|| {
                    // One screen on each side can only be the same screen.
                    (all.len() == 1 && listed.len() == 1).then(|| listed[0].no)
                });
                (
                    Screen {
                        display: d.clone(),
                        argyll_no: no,
                        ..s.clone()
                    },
                    true,
                )
            }
            None => (s.clone(), false),
        })
        .collect();
    Fresh { screens: out, all }
}

/// One screen's row of the check.
#[derive(Debug, Clone)]
pub struct ScreenRow {
    pub name: String,
    pub key: String,
    /// False when the screen is not connected now: nothing was read from it.
    pub present: bool,
    /// The monitor's own settings against what the kit last left in them.
    pub monitor: MonitorState,
    /// How this monitor keeps its settings (the strategy and where it comes from).
    pub persist: persist::Resolved,
    /// Monitor codes outside the standard list that read differently from the last power test: a hint, not proof.
    pub hint_codes: Vec<u8>,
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
            && self.screens.iter().all(|s| {
                matches!(s.curves, Curves::Loaded(_) | Curves::NoCurves)
                    && !s.refresh_low
                    && s.monitor.drifted().is_none()
            })
    }
}

/// Look at every screen, each found again by key first. Reads only and writes no file.
pub fn check(cfg: &Config, screens: &[Screen]) -> Report {
    let chip = chip();
    let fresh = refresh(screens);
    let rules = Rules::load();
    let naming = Naming::load();
    let pcfg = persist::config().ok();
    let store = persist::Store::load();
    let rows = fresh
        .screens
        .iter()
        .map(|(s, present)| {
            let d = &s.display;
            let resolved = pcfg
                .as_ref()
                .map(|c| {
                    persist::resolve(c, d, &s.brand, Some(&s.persist), None, store.get(&s.key))
                })
                .unwrap_or_default();
            let (curves, monitor) = if *present {
                (
                    match s.argyll_no {
                        Some(n) => read_curves(cfg, n),
                        None => Curves::Unknown("the colour tools do not list this screen".into()),
                    },
                    drift::check(d, &fresh.all, &DisplayDirs::new(&naming, &s.name), &rules),
                )
            } else {
                let gone = "this screen is not connected now".to_string();
                (
                    Curves::Unknown(gone.clone()),
                    MonitorState::Unreadable(gone),
                )
            };
            ScreenRow {
                name: s.name.clone(),
                key: s.key.clone(),
                present: *present,
                monitor,
                persist: resolved,
                hint_codes: if *present {
                    store
                        .get(&s.key)
                        .map(|l| drift::sweep_hint(d, &l.sweep))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                },
                curves,
                profile: present
                    .then(|| {
                        profile::current(d)
                            .ok()
                            .flatten()
                            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    })
                    .flatten(),
                refresh_hz: d.refresh_hz,
                best_hz: d.max_refresh_hz,
                refresh_low: *present && d.refresh_low(),
                no_op_chip: cfg!(target_os = "macos") && cfg.no_op_chip(&d.computer, &chip),
            }
        })
        .collect();
    Report {
        screens: rows,
        loader: loader::state(),
        mac: mac_checks(cfg),
        mac_reminders: if cfg!(target_os = "macos") {
            cfg.mac_reminders.clone()
        } else {
            Vec::new()
        },
    }
}

/// The connected screens as the window names them, capture devices left out.
pub fn connected_screens() -> Result<Vec<Screen>> {
    let displays = crate::display::list()?;
    let listed = argyll::list_displays().unwrap_or_default();
    let (monitors, _) = crate::data::monitors().unwrap_or_default();
    let names = crate::naming::cli_names(&displays, &monitors, false);
    let naming = Naming::load();
    Ok(displays
        .iter()
        .zip(names)
        .filter(|(d, _)| !crate::data::is_capture_device(d))
        .map(|(d, name)| {
            let no = argyll::match_display(&listed, d)
                .or_else(|| (displays.len() == 1 && listed.len() == 1).then(|| listed[0].no));
            Screen::new(
                d,
                &name,
                no,
                crate::data::monitor_for(&monitors, d),
                &naming,
            )
        })
        .collect())
}

/// Look at the screens that are connected now (the `check-setup` command).
pub fn check_connected(cfg: &Config) -> Result<Report> {
    Ok(check(cfg, &connected_screens()?))
}
