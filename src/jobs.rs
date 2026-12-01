//! The long jobs of a session, run on worker threads: monitor set-up with saved settings, readings, the brightness and
//! white loops, the calibration (with its loader guard and refinement), the check and the install, and undo.
//! Nothing here knows about the window: jobs report through an [`Emit`] closure and return an [`Outcome`].

use crate::{
    analyse::{self, Analysis},
    argyll::{self, Curve, DispcalSpec, ReadOpts},
    data::{self, Pipeline, Target},
    ddc::{Caps, Ddc, Saved, Vcp},
    display::Display,
    loader,
    progress::{Progress, Tracker},
    report::Change,
    results::{self, Backup},
    solve::{self, WhiteSolve},
    ti3::Ti3,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

/// How a job reports while it runs.
pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Detect,
    Instruments,
    Setup,
    Read,
    Quick,
    DimmingBlack,
    DimmingWhite,
    Brightness,
    White,
    Calibrate,
    Verify,
    Undo,
    /// Switch the Windows calibration loader on again, through the administrator prompt.
    EnableLoader,
}

pub enum Event {
    Progress {
        idx: usize,
        progress: Progress,
    },
    /// Something the report should say about this screen (a text key).
    Note {
        idx: usize,
        key: &'static str,
    },
    /// A live reading from a loop (brightness, white).
    Reading {
        idx: usize,
        reading: Reading,
    },
    Done {
        job: Job,
        idx: usize,
        result: Result<Outcome, String>,
    },
}

/// One white reading.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    pub nits: f64,
    pub xy: [f64; 2],
    pub uv: [f64; 2],
    pub duv: f64,
}

pub enum Outcome {
    Detected(Box<Detected>),
    Instruments(Vec<(u32, String)>),
    Setup(DdcInfo),
    Reading(Reading),
    Quick {
        analysis: Box<Analysis>,
        solve: Option<WhiteSolve>,
    },
    /// Black patch level in cd/m2 for one surround.
    Black(f64),
    Adjusted {
        reading: Option<Reading>,
        reached: bool,
        changes: Vec<Change>,
        note: Option<String>,
    },
    Calibrated {
        profile: PathBuf,
        cal: PathBuf,
    },
    Verified {
        analysis: Box<Analysis>,
        installed: bool,
        loader_off: bool,
    },
    Undone(Vec<String>),
    /// The loader's state after the administrator step: `Some(true)` on.
    Loader(Option<bool>),
}

pub struct Detected {
    pub displays: Vec<Display>,
    pub argyll_displays: Vec<argyll::ArgyllDisplay>,
    pub instruments: Vec<(u32, String)>,
    /// Why Argyll could not be asked, when it could not.
    pub argyll_error: Option<String>,
}

/// Everything a job needs to know about one screen.
#[derive(Debug, Clone)]
pub struct Unit {
    pub idx: usize,
    pub display: Display,
    pub argyll_no: u32,
    pub instrument: u32,
    pub ccss: Option<PathBuf>,
    /// This screen's results folder. Always a real folder: a job never writes into the current folder.
    pub run_dir: PathBuf,
    /// The monitor data file's `ddc_allowed`.
    pub allowed: Option<Vec<u8>>,
    pub caps: Option<Caps>,
    pub gains: GainRules,
}

/// What the monitor data file says about the colour gains.
#[derive(Debug, Clone, Copy, Default)]
pub struct GainRules {
    /// The gain value that counts as normal.
    pub nominal: Option<u32>,
    /// The colour preset (code 0x14) in which the gains act.
    pub need_preset: Option<u32>,
}

impl Unit {
    /// The file name the finished profile is installed under: this monitor and this run, so profiles of several
    /// screens never overwrite each other (nor a profile the person already had).
    fn profile_file_name(&self) -> String {
        let run = self
            .run_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = results::safe_name(&self.display.monitor_id());
        let mut name = format!("{id}_{run}.icm");
        let mut n = 2;
        while self.run_dir.join(&name).exists() {
            name = format!("{id}_{run}-{n}.icm");
            n += 1;
        }
        name
    }

    /// What Windows and macOS show for the profile in their colour settings.
    fn profile_description(&self) -> String {
        format!(
            "{} {}",
            self.display.name,
            chrono::Local::now().format("%Y-%m-%d %H:%M")
        )
    }

    fn require_run_dir(&self) -> Result<()> {
        if self.run_dir.as_os_str().is_empty() {
            bail!("no results folder for this screen; nothing was measured");
        }
        fs::create_dir_all(&self.run_dir)
            .with_context(|| format!("cannot create {}", self.run_dir.display()))
    }

    /// A straight-line curve file in the run folder, to measure through with no curve applied.
    fn linear_cal(&self) -> Result<PathBuf> {
        self.require_run_dir()?;
        let p = self.run_dir.join("linear.cal");
        if !p.is_file() {
            argyll::write_linear_cal(&p)?;
        }
        Ok(p)
    }
}

#[derive(Debug, Clone, Default)]
pub struct DdcInfo {
    pub saved: Vec<Saved>,
    pub caps: Option<Caps>,
    pub brightness: Option<Vcp>,
    /// Why DDC cannot be used, as a text key.
    pub unavailable: Option<&'static str>,
    /// The system's own words about why (also written to `run.log`).
    pub detail: Option<String>,
}

impl DdcInfo {
    pub fn has_code(&self, code: u8) -> bool {
        self.caps
            .as_ref()
            .is_some_and(|c| c.vcp.contains_key(&code))
    }

    pub fn has_gains(&self) -> bool {
        [0x16, 0x18, 0x1A].iter().all(|c| self.has_code(*c))
    }
}

// ---- detect ---------------------------------------------------------------------------------------------------

pub fn detect() -> Result<Detected> {
    let displays = crate::display::list()?;
    let (argyll_displays, instruments, argyll_error) =
        match (argyll::list_displays(), argyll::list_instruments()) {
            (Ok(d), Ok(i)) => (d, i, None),
            // The real reason (a missing tools folder, a tool that will not start) is what gets shown.
            (d, i) => {
                let why = d
                    .as_ref()
                    .err()
                    .or(i.as_ref().err())
                    .map(|e| format!("{e:#}"));
                (d.unwrap_or_default(), i.unwrap_or_default(), why)
            }
        };
    Ok(Detected {
        displays,
        argyll_displays,
        instruments: instruments
            .into_iter()
            .filter(|(_, t)| argyll::is_colorimeter(t))
            .collect(),
        argyll_error,
    })
}

pub fn instruments() -> Result<Vec<(u32, String)>> {
    Ok(argyll::list_instruments()?
        .into_iter()
        .filter(|(_, t)| argyll::is_colorimeter(t))
        .collect())
}

// ---- monitor set-up -------------------------------------------------------------------------------------------

/// Open the monitor's DDC link, read what it lists and save the settings that may be changed, in `backup.json`.
pub fn setup(u: &Unit, monitor_name: &str) -> Result<DdcInfo> {
    u.require_run_dir()?;
    let run = results::RunDir {
        path: u.run_dir.clone(),
    };
    let mut info = DdcInfo::default();
    if u.display.built_in {
        info.unavailable = Some("note_built_in_no_ddc");
    } else {
        let opened = Ddc::open(&u.display).and_then(|mut ddc| {
            let caps = ddc.load_caps()?.clone();
            Ok((ddc, caps))
        });
        match opened {
            Err(e) => {
                info.unavailable = Some("ddc_not_available");
                info.detail = Some(format!("{e:#}"));
                let _ = run.log(&format!("{monitor_name}: no DDC ({e:#})"));
            }
            Ok((mut ddc, caps)) => {
                info.saved = ddc.backup(u.allowed.as_deref());
                info.brightness = ddc.read(0x10).ok();
                info.caps = Some(caps);
            }
        }
    }
    // The person's own profile for this screen, so undo can put it back rather than leave the system's default.
    let previous_profile = match crate::profile::current(&u.display) {
        Ok(p) => p.map(|p| p.display().to_string()),
        Err(e) => {
            let _ = run.log(&format!("{monitor_name}: current profile unknown ({e:#})"));
            None
        }
    };
    let backup = Backup {
        created: results::timestamp(),
        monitor_id: u.display.monitor_id(),
        instance: u.display.instance.clone(),
        display_name: monitor_name.to_string(),
        ddc: info.saved.clone(),
        refresh_hz: u.display.refresh_hz,
        loader_was_on: loader::state(),
        previous_profile,
    };
    // Nothing is changed before the backup is on disk: a failed write stops the screen here.
    run.save_backup(&backup).with_context(|| {
        format!(
            "cannot save the settings before changing anything in {} (is the stick full or read-only?)",
            u.run_dir.display()
        )
    })?;
    run.log(&format!(
        "set up {monitor_name}: {} saved settings",
        info.saved.len()
    ))?;
    Ok(info)
}

fn open_ddc(u: &Unit) -> Result<Ddc> {
    let mut d = Ddc::open(&u.display)?;
    d.caps = u.caps.clone();
    if d.caps.is_none() {
        d.load_caps()?;
    }
    Ok(d)
}

// ---- readings -------------------------------------------------------------------------------------------------

fn stamp() -> String {
    chrono::Local::now().format("%H%M%S%3f").to_string()
}

fn run_measure(
    u: &Unit,
    patches: &str,
    opts: &ReadOpts,
    cancel: &AtomicBool,
    mut on_line: impl FnMut(&str),
) -> Result<Ti3> {
    u.require_run_dir()?;
    let base = u.run_dir.join(format!("read-{patches}-{}", stamp()));
    argyll::measure(
        &argyll::Measurement {
            display: u.argyll_no,
            instrument: u.instrument,
            ccss: &u.ccss,
            ti1: &data::patches(patches),
            base: &base,
            opts,
        },
        Some(cancel),
        &mut on_line,
    )?;
    Ti3::read(&base.with_extension("ti3"))
}

fn white_reading(t: &Ti3) -> Result<Reading> {
    let w = t.find(100.0, 100.0, 100.0).context("no white patch")?.xyz;
    Ok(Reading {
        nits: w[1],
        xy: solve::xy(w),
        uv: solve::uv(w),
        duv: solve::duv_from_d65(w),
    })
}

/// Options for a reading: through no curve at all (`linear`, for the loops that set brightness and white, which
/// must not be biased by a curve the video card already holds) or through whatever the screen shows now.
fn read_opts(u: &Unit, linear: bool) -> Result<ReadOpts> {
    Ok(ReadOpts {
        cal: if linear { Some(u.linear_cal()?) } else { None },
        ..ReadOpts::default()
    })
}

/// One white patch, through no curve (the live reading of the brightness and white screens).
pub fn read_white(u: &Unit, cancel: &AtomicBool) -> Result<Reading> {
    white_reading(&run_measure(
        u,
        "white",
        &read_opts(u, true)?,
        cancel,
        |_| {},
    )?)
}

/// The quick patch set: white, black, greys and primaries, with the measurement and its analysis. `linear` measures
/// through no curve (the white loop); otherwise the screen is read as it looks now.
pub fn read_quick(
    u: &Unit,
    linear: bool,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<(Ti3, Analysis)> {
    let mut n = 0u32;
    let t = run_measure(u, "quick", &read_opts(u, linear)?, cancel, |l| {
        if crate::progress::parse_patch_line(&l.to_lowercase()).is_some() {
            n += 1;
            emit(Event::Progress {
                idx: u.idx,
                progress: Progress {
                    stage: "stage_quick".into(),
                    readings: n,
                    fraction: n as f32 / 14.0,
                    note: String::new(),
                },
            });
        }
    })?;
    let a = analyse::analyse(&t)?;
    Ok((t, a))
}

/// Black patch level with the rest of the screen black (`fill`) or showing whatever the window above it shows.
pub fn read_black(u: &Unit, fill: bool, cancel: &AtomicBool) -> Result<f64> {
    if !fill {
        // The white surround window is opened by the screen that asked; give it a moment to appear.
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
    let opts = ReadOpts {
        fill_black: fill,
        patch_size: 0.6,
        ..Default::default()
    };
    let t = run_measure(u, "bw", &opts, cancel, |_| {})?;
    let k = t.find(0.0, 0.0, 0.0).context("no black patch")?;
    Ok(k.xyz[1])
}

// ---- loops that change the monitor ----------------------------------------------------------------------------

fn gain_codes() -> [u8; 3] {
    [0x16, 0x18, 0x1A]
}

/// Step brightness (code 0x10) until the white reading is inside the band.
pub fn set_brightness(
    u: &Unit,
    goal_nits: f64,
    pipe: &Pipeline,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<Outcome> {
    let mut ddc = open_ddc(u)?;
    let start = ddc.read(0x10)?;
    // From here the monitor may change: a session that dies now is offered the put-back on the next start.
    crate::undo::mark_started(&u.run_dir)?;
    let mut cur = start.cur;
    let mut last: Option<Reading> = None;
    let mut reached = false;
    let mut note = None;
    for _ in 0..pipe.brightness_rounds {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            bail!("stopped");
        }
        let r = read_white(u, cancel)?;
        emit(Event::Reading {
            idx: u.idx,
            reading: r,
        });
        last = Some(r);
        if (r.nits - goal_nits).abs() <= goal_nits * pipe.brightness_band_pct / 100.0 {
            reached = true;
            break;
        }
        let want = (f64::from(cur) * goal_nits / r.nits.max(0.1))
            .round()
            .clamp(0.0, f64::from(start.max)) as u32;
        if want == cur {
            note = Some("brightness_at_limit".to_string());
            break;
        }
        ddc.write_checked(0x10, want, u.allowed.as_deref())?;
        cur = want;
    }
    Ok(Outcome::Adjusted {
        reading: last,
        reached,
        changes: vec![Change {
            what: "Brightness".into(),
            old: start.cur.to_string(),
            new: cur.to_string(),
        }],
        note,
    })
}

/// Solve and write red, green and blue gain until white is inside the goal ring.
pub fn set_white(
    u: &Unit,
    pipe: &Pipeline,
    goal_xy: [f64; 2],
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<Outcome> {
    let mut ddc = open_ddc(u)?;
    // On some monitors the gains do nothing outside one colour preset: say so before writing anything.
    if let Some(need) = u.gains.need_preset
        && ddc.read(0x14)?.cur != need
    {
        return Ok(Outcome::Adjusted {
            reading: None,
            reached: false,
            changes: vec![],
            note: Some("white_needs_preset".to_string()),
        });
    }
    crate::undo::mark_started(&u.run_dir)?;
    let start: Vec<Vcp> = gain_codes()
        .iter()
        .map(|c| ddc.read(*c))
        .collect::<Result<_>>()?;
    let max_of = |i: usize| f64::from(start[i].max.max(1));
    // A gain only goes down from where it started, or up to the normal value the data file names: a gain above
    // its normal level clips that colour.
    let ceiling: Vec<u32> = start
        .iter()
        .map(|v| v.cur.max(u.gains.nominal.unwrap_or(0)).min(v.max))
        .collect();
    let limits: [f64; 3] = std::array::from_fn(|i| 100.0 * f64::from(ceiling[i]) / max_of(i));
    let mut gains: Vec<f64> = (0..3)
        .map(|i| 100.0 * f64::from(start[i].cur) / max_of(i))
        .collect();
    let mut cur: Vec<u32> = start.iter().map(|v| v.cur).collect();
    let (mut last, mut reached, mut note) = (None, false, None);
    // The error before the first write, to tell gains that do nothing from gains that work.
    let mut first_error: Option<f64> = None;
    let (mut wrote, mut effect_seen) = (false, false);
    for _ in 0..pipe.white_rounds {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            bail!("stopped");
        }
        let (t, a) = read_quick(u, true, cancel, emit)?;
        let r = Reading {
            nits: a.white_nits,
            xy: a.white_xy,
            uv: a.white_uv,
            duv: a.duv,
        };
        emit(Event::Reading {
            idx: u.idx,
            reading: r,
        });
        last = Some(r);
        // Distance from the goal white (D65, or the trusted screen's white), not always from D65.
        let error = solve::uv_distance(a.white_uv, solve::uv_from_xy(goal_xy));
        if error <= pipe.white_goal_duv {
            reached = true;
            break;
        }
        if wrote
            && !effect_seen
            && let Some(e0) = first_error
            && e0 > 4.0 * pipe.white_goal_duv
            && error > 0.85 * e0
        {
            // A large move was written and the white hardly moved: this monitor is ignoring the gains. Put them
            // back rather than drive them to the ends.
            for (i, code) in gain_codes().iter().enumerate() {
                if cur[i] != start[i].cur {
                    let _ = ddc.write_checked(*code, start[i].cur, u.allowed.as_deref());
                    cur[i] = start[i].cur;
                }
            }
            note = Some("white_gains_ignored".to_string());
            break;
        }
        // The first big write made a difference, so the gains act on this monitor.
        effect_seen |= wrote;
        first_error.get_or_insert(error);
        // The next gains are worked out from where the gains are now.
        let next = solve::white_solve_to(
            &t,
            [gains[0], gains[1], gains[2]],
            pipe.white_gain_exponent,
            None,
            goal_xy,
            limits,
        )?
        .next;
        let mut big_move = false;
        for (i, code) in gain_codes().iter().enumerate() {
            let value = ((f64::from(next[i]) / 100.0 * max_of(i)).round() as u32).min(ceiling[i]);
            if value != cur[i] {
                big_move |= f64::from(value.abs_diff(cur[i])) >= 0.03 * max_of(i);
                ddc.write_checked(*code, value, u.allowed.as_deref())?;
                cur[i] = value;
            }
            gains[i] = 100.0 * f64::from(value) / max_of(i);
        }
        wrote = big_move;
    }
    let names = ["Red", "Green", "Blue"];
    Ok(Outcome::Adjusted {
        reading: last,
        reached,
        changes: (0..3)
            .filter(|i| cur[*i] != start[*i].cur)
            .map(|i| Change {
                what: names[i].into(),
                old: start[i].cur.to_string(),
                new: cur[i].to_string(),
            })
            .collect(),
        note,
    })
}

// ---- calibrate ------------------------------------------------------------------------------------------------

/// The goal of one calibration, resolved from a preset or a reference screen.
#[derive(Debug, Clone)]
pub struct Goal {
    pub white_xy: [f64; 2],
    pub curve: Curve,
    pub nits: Option<f64>,
}

impl Goal {
    pub fn from_target(t: &Target, nits_override: Option<f64>) -> Goal {
        let g = t.gamma.unwrap_or(2.2);
        Goal {
            white_xy: t.white_xy,
            curve: match t.curve.as_str() {
                "bt1886" => Curve::Bt1886(g),
                "srgb" => Curve::Srgb,
                _ => Curve::Power(g),
            },
            nits: nits_override.or(t.nits),
        }
    }

    pub fn gamma(&self) -> f64 {
        match self.curve {
            Curve::Power(g) | Curve::Bt1886(g) => g,
            Curve::Srgb => 2.2,
        }
    }
}

/// Full calibration with the Windows loader paused (and always put back), then the refinement rounds.
pub fn calibrate(
    u: &Unit,
    goal: &Goal,
    pipe: &Pipeline,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<(PathBuf, PathBuf)> {
    u.require_run_dir()?;
    crate::undo::mark_started(&u.run_dir)?;
    let guard = loader::LoaderGuard::pause();
    if guard.not_paused {
        emit(Event::Note {
            idx: u.idx,
            key: "note_loader_not_paused",
        });
    }
    let base = u.run_dir.join("calibration");
    let profile = base.with_extension("icm");
    let spec = DispcalSpec {
        display: u.argyll_no,
        instrument: u.instrument,
        ccss: u.ccss.clone(),
        white_xy: goal.white_xy,
        curve: goal.curve.clone(),
        nits: goal.nits,
        quality: pipe.quality,
        out_base: base.clone(),
        profile: Some(profile.clone()),
        description: Some(u.profile_description()),
    };
    let log = results::RunDir {
        path: u.run_dir.clone(),
    };
    let mut tr = Tracker::new(&pipe.stage, pipe.expected_measurements);
    let r = argyll::calibrate(&spec, Some(cancel), |l| {
        let _ = log.log(l);
        if let Some(p) = tr.feed(l) {
            emit(Event::Progress {
                idx: u.idx,
                progress: p,
            });
        }
    })?;
    if !r.ok() {
        bail!("the calibration tool stopped with an error; see run.log");
    }
    let mut current = profile;
    for round in 1..=pipe.refine_rounds {
        let before_cal = u
            .run_dir
            .join(format!("calibration.before-refine-{round}.cal"));
        let before_icm = u
            .run_dir
            .join(format!("calibration.before-refine-{round}.icm"));
        fs::copy(base.with_extension("cal"), &before_cal)?;
        fs::copy(&current, &before_icm)?;
        let mut tr = Tracker::new(&pipe.stage, pipe.expected_measurements);
        let r = argyll::run_with(
            "dispcal",
            &argyll::dispcal_update_args(u.argyll_no, u.instrument, &u.ccss, pipe.quality, &base),
            argyll::ENTERS_CALIBRATE,
            Some(cancel),
            |l| {
                let _ = log.log(l);
                if let Some(mut p) = tr.feed(l) {
                    p.stage = "stage_refine".into();
                    emit(Event::Progress {
                        idx: u.idx,
                        progress: p,
                    });
                }
            },
        )?;
        if !r.ok() {
            bail!("the refinement stopped with an error; see run.log");
        }
        // dispcal -u rewrites only the .cal; the new curve goes into a copy of the profile.
        let next = u.run_dir.join(format!("calibration-r{round}.icm"));
        let r = argyll::run(
            "iccvcgt",
            &argyll::iccvcgt_args(&before_icm, &base.with_extension("cal"), &next),
            0,
            |l| {
                let _ = log.log(l);
            },
        )?;
        if !r.ok() || !next.is_file() {
            bail!("the new curve could not be put into the profile; see run.log");
        }
        current = next;
    }
    // The profile that is installed has its own name (this monitor, this run); the working copies keep theirs.
    let finished = u.run_dir.join(u.profile_file_name());
    fs::copy(&current, &finished)
        .with_context(|| format!("cannot write {}", finished.display()))?;
    Ok((finished, base.with_extension("cal")))
}

// ---- verify and install ---------------------------------------------------------------------------------------

/// The program's own check (never dispcal's): measure the verification patches with the new calibration applied,
/// then install the profile for the current user and switch the loader back on.
pub fn verify_and_install(
    u: &Unit,
    profile: &Path,
    cal: &Path,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<(Analysis, bool, bool)> {
    crate::undo::mark_started(&u.run_dir)?;
    let analysis = {
        let guard = loader::LoaderGuard::pause();
        if guard.not_paused {
            emit(Event::Note {
                idx: u.idx,
                key: "note_loader_not_paused",
            });
        }
        let opts = ReadOpts {
            cal: Some(cal.to_path_buf()),
            ..Default::default()
        };
        let mut n = 0u32;
        let t = run_measure(u, "verify", &opts, cancel, |l| {
            if crate::progress::parse_patch_line(&l.to_lowercase()).is_some() {
                n += 1;
                emit(Event::Progress {
                    idx: u.idx,
                    progress: Progress {
                        stage: "stage_verify".into(),
                        readings: n,
                        fraction: n as f32 / 61.0,
                        note: String::new(),
                    },
                });
            }
        })?;
        analyse::analyse(&t)?
    };
    let log = results::RunDir {
        path: u.run_dir.clone(),
    };
    // A profile of the same name that is already installed (the person's own, or another screen's) is never
    // overwritten: the new one stays in the results folder and the report says it was not switched on.
    let name = profile
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let taken = installed_copy_exists(&name);
    if taken {
        let _ = log.log(&format!(
            "not installed: a profile named {name} is already in the system's colour folder"
        ));
    }
    // The path recorded for undo: the copy ColorSync uses on a Mac, else the profile itself.
    #[allow(unused_mut)]
    let mut recorded = profile.to_path_buf();
    #[allow(unused_mut)]
    let mut installed = false;
    #[cfg(target_os = "macos")]
    if !taken && let Ok(id) = u.display.gdi_name.parse::<u32>() {
        match crate::colorsync::install(id, profile) {
            Ok(copy) => {
                installed = true;
                recorded = copy;
            }
            Err(e) => {
                let _ = log.log(&format!("ColorSync install failed ({e:#}); trying dispwin"));
            }
        }
    }
    if !installed && !taken {
        let r = argyll::run(
            "dispwin",
            &argyll::dispwin_install_args(u.argyll_no, profile),
            0,
            |l| {
                let _ = log.log(l);
            },
        )?;
        installed = r.ok();
    }
    let loader_off = loader::state() == Some(false);
    if installed {
        let _ = log.log(&format!("installed {}", recorded.display()));
        fs::write(
            u.run_dir.join("installed.txt"),
            recorded.display().to_string(),
        )?;
        // Quitting from here on is not a crash: recovery offers only the loader if it is still off.
        let _ = crate::undo::mark_complete(&u.run_dir);
    }
    Ok((analysis, installed, loader_off))
}

/// Whether a profile of this name is already in the folder the system loads profiles from.
fn installed_copy_exists(name: &str) -> bool {
    #[cfg(windows)]
    return crate::profile::color_dir().is_ok_and(|d| d.join(name).exists());
    #[cfg(target_os = "macos")]
    return crate::colorsync::profiles_dir().is_ok_and(|d| d.join(name).exists());
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = name;
        false
    }
}

// ---- undo -----------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum UndoWhat {
    Settings,
    Profile,
    Both,
    /// Only the Windows calibration loader (a finished run that is already as the person wants it).
    Loader,
}

/// What an undo did, one plain line each, and what it could not do.
#[derive(Debug, Default)]
pub struct UndoReport {
    pub done: Vec<String>,
    pub failed: Vec<String>,
}

impl UndoReport {
    /// The report as one result: Ok with the lines done when nothing failed, else an error that names both.
    pub fn into_result(self) -> Result<Vec<String>, String> {
        if self.failed.is_empty() {
            Ok(self.done)
        } else {
            Err(self
                .done
                .into_iter()
                .chain(self.failed)
                .collect::<Vec<_>>()
                .join("; "))
        }
    }
}

fn restore_settings(
    display: Option<&Display>,
    backup: &Backup,
    allowed: Option<&[u8]>,
) -> Result<Vec<String>> {
    let d = display.context("that screen is not connected")?;
    let mut ddc = Ddc::open(d)?;
    ddc.load_caps()?;
    Ok(ddc.restore(&backup.ddc, allowed))
}

/// Take the installed profile off the display and put the person's earlier one back.
fn remove_profile(
    display: Option<&Display>,
    argyll_no: Option<u32>,
    installed: &Path,
    previous: Option<&Path>,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    if let Some(id) = display.and_then(|d| d.gdi_name.parse::<u32>().ok()) {
        return crate::colorsync::uninstall(id, installed, previous);
    }
    let n = argyll_no.context("that screen is not connected")?;
    let r = argyll::run(
        "dispwin",
        &argyll::dispwin_uninstall_args(n, installed),
        0,
        |_| {},
    )?;
    if !r.ok() {
        bail!("the colour tools could not remove it");
    }
    if let (Some(prev), Some(d)) = (previous.filter(|p| p.is_file()), display) {
        crate::profile::set_current(d, prev)?;
    }
    Ok(())
}

/// Put back what a run changed, from its `backup.json`. Each part runs on its own: one that fails is reported and
/// the rest still run, and the Windows loader is always looked at last. Err only when the backup cannot be read.
pub fn undo_run(
    run_dir: &Path,
    display: Option<&Display>,
    argyll_no: Option<u32>,
    what: UndoWhat,
    allowed: Option<&[u8]>,
) -> Result<UndoReport> {
    let backup = results::load_backup(&run_dir.join("backup.json"))?;
    let name = backup.display_name.clone();
    let mut r = UndoReport::default();
    if matches!(what, UndoWhat::Settings | UndoWhat::Both) && !backup.ddc.is_empty() {
        match restore_settings(display, &backup, allowed) {
            Ok(failed) if failed.is_empty() => r.done.push(format!("{name}: settings put back")),
            Ok(failed) => r
                .failed
                .extend(failed.into_iter().map(|f| format!("{name}: {f}"))),
            Err(e) => r
                .failed
                .push(format!("{name}: settings not put back ({e:#})")),
        }
    }
    if matches!(what, UndoWhat::Profile | UndoWhat::Both)
        && let Ok(p) = fs::read_to_string(run_dir.join("installed.txt"))
    {
        let previous = backup.previous_profile.as_deref().map(Path::new);
        match remove_profile(display, argyll_no, Path::new(p.trim()), previous) {
            Ok(()) => {
                match fs::rename(run_dir.join("installed.txt"), run_dir.join("removed.txt")) {
                    Ok(()) => {}
                    Err(e) => r
                        .failed
                        .push(format!("{name}: cannot note the removal ({e})")),
                }
                r.done.push(format!(
                    "{name}: new colour profile removed{}",
                    if previous.is_some() {
                        ", the earlier one is back"
                    } else {
                        ""
                    }
                ));
            }
            Err(e) => r.failed.push(format!(
                "{name}: the new colour profile was not removed ({e:#})"
            )),
        }
    }
    if backup.loader_was_on == Some(true) && loader::state() == Some(false) {
        match loader::enable() {
            Ok(()) => r
                .done
                .push("Windows calibration loader turned back on".to_string()),
            Err(e) => r
                .failed
                .push(format!("Windows calibration loader is still off ({e:#})")),
        }
    }
    Ok(r)
}

/// Switch the Windows calibration loader on through the administrator prompt, and say what it is afterwards.
fn enable_loader_elevated() -> Result<Option<bool>> {
    // The result of the elevated step is checked against the loader itself, not taken from the prompt.
    let asked = crate::sys::run_elevated("enable-loader");
    let state = loader::state();
    match (asked, state) {
        (_, Some(true)) => Ok(state),
        (Err(e), _) => Err(e),
        (Ok(()), _) => bail!("the loader is still off"),
    }
}

/// A stopped or failed dispcal/dispread never puts the video card's curves back: load the installed profile's
/// calibration again so the screen is left as it was.
fn restore_curves(u: &Unit) {
    let _ = argyll::run(
        "dispwin",
        &[format!("-d{}", u.argyll_no), "-L".to_string()],
        0,
        |_| {},
    );
}

// ---- requests -------------------------------------------------------------------------------------------------

/// What the window asks a worker thread to do.
pub enum Request {
    Detect,
    Instruments,
    Setup {
        unit: Unit,
        name: String,
    },
    Read(Unit),
    /// A reading of a screen that is not connected to this computer.
    Spot(Unit),
    Quick(Unit, Pipeline),
    Black {
        unit: Unit,
        fill: bool,
    },
    Brightness {
        unit: Unit,
        nits: f64,
        pipe: Pipeline,
    },
    White {
        unit: Unit,
        pipe: Pipeline,
        goal_xy: [f64; 2],
    },
    Calibrate {
        unit: Unit,
        goal: Goal,
        pipe: Pipeline,
    },
    Verify {
        unit: Unit,
        profile: PathBuf,
        cal: PathBuf,
    },
    Undo {
        unit: Unit,
        what: UndoWhat,
    },
    EnableLoader,
}

impl Request {
    pub fn job(&self) -> Job {
        match self {
            Request::Detect => Job::Detect,
            Request::Instruments => Job::Instruments,
            Request::Setup { .. } => Job::Setup,
            Request::Read(_) | Request::Spot(_) => Job::Read,
            Request::Quick(..) => Job::Quick,
            Request::Black { fill: true, .. } => Job::DimmingBlack,
            Request::Black { .. } => Job::DimmingWhite,
            Request::Brightness { .. } => Job::Brightness,
            Request::White { .. } => Job::White,
            Request::Calibrate { .. } => Job::Calibrate,
            Request::Verify { .. } => Job::Verify,
            Request::Undo { .. } => Job::Undo,
            Request::EnableLoader => Job::EnableLoader,
        }
    }

    pub fn idx(&self) -> usize {
        match self {
            Request::Detect | Request::Instruments | Request::EnableLoader => 0,
            Request::Setup { unit, .. }
            | Request::Read(unit)
            | Request::Spot(unit)
            | Request::Quick(unit, _)
            | Request::Black { unit, .. }
            | Request::Brightness { unit, .. }
            | Request::White { unit, .. }
            | Request::Calibrate { unit, .. }
            | Request::Verify { unit, .. }
            | Request::Undo { unit, .. } => unit.idx,
        }
    }

    fn run(self, cancel: &AtomicBool, emit: &Emit) -> Result<Outcome> {
        match self {
            Request::Detect => Ok(Outcome::Detected(Box::new(detect()?))),
            Request::Instruments => Ok(Outcome::Instruments(instruments()?)),
            Request::Setup { unit, name } => Ok(Outcome::Setup(setup(&unit, &name)?)),
            Request::Read(u) => Ok(Outcome::Reading(read_white(&u, cancel)?)),
            Request::Spot(u) => Ok(Outcome::Reading(read_spot(u.instrument, &u.ccss, cancel)?)),
            Request::Quick(u, pipe) => {
                let (t, analysis) = read_quick(&u, false, cancel, emit)?;
                let solve = solve::white_solve(&t, [100.0; 3], pipe.white_gain_exponent, None).ok();
                Ok(Outcome::Quick {
                    analysis: Box::new(analysis),
                    solve,
                })
            }
            Request::Black { unit, fill } => Ok(Outcome::Black(read_black(&unit, fill, cancel)?)),
            Request::Brightness { unit, nits, pipe } => {
                set_brightness(&unit, nits, &pipe, cancel, emit)
            }
            Request::White {
                unit,
                pipe,
                goal_xy,
            } => set_white(&unit, &pipe, goal_xy, cancel, emit),
            Request::Calibrate { unit, goal, pipe } => {
                let (profile, cal) = calibrate(&unit, &goal, &pipe, cancel, emit)
                    .inspect_err(|_| restore_curves(&unit))?;
                Ok(Outcome::Calibrated { profile, cal })
            }
            Request::Verify { unit, profile, cal } => {
                let (analysis, installed, loader_off) =
                    verify_and_install(&unit, &profile, &cal, cancel, emit)
                        .inspect_err(|_| restore_curves(&unit))?;
                Ok(Outcome::Verified {
                    analysis: Box::new(analysis),
                    installed,
                    loader_off,
                })
            }
            Request::Undo { unit, what } => {
                let report = undo_run(
                    &unit.run_dir,
                    Some(&unit.display),
                    Some(unit.argyll_no),
                    what,
                    unit.allowed.as_deref(),
                )?;
                report
                    .into_result()
                    .map(Outcome::Undone)
                    .map_err(|e| anyhow::anyhow!(e))
            }
            Request::EnableLoader => Ok(Outcome::Loader(enable_loader_elevated()?)),
        }
    }
}

/// Run a request on its own thread; the result (also a panic) arrives as an [`Event::Done`].
pub fn spawn(req: Request, cancel: Arc<AtomicBool>, emit: Emit) {
    let (job, idx) = (req.job(), req.idx());
    std::thread::spawn(move || {
        let e2 = emit.clone();
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| req.run(&cancel, &e2)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the program hit an unexpected problem")))
                .map_err(|e| format!("{e:#}"));
        emit(Event::Done { job, idx, result });
    });
}

// ---- a screen that is not connected ---------------------------------------------------------------------------

/// `Result is XYZ: 123.4 130.2 140.1, D50 Lab: ...` -> the XYZ.
pub fn parse_spot_xyz(lines: &[String]) -> Option<[f64; 3]> {
    lines.iter().find_map(|l| {
        let v = l.trim().strip_prefix("Result is XYZ:")?;
        let mut n = v
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map_while(|s| s.parse::<f64>().ok());
        Some([n.next()?, n.next()?, n.next()?])
    })
}

/// One spot reading with `spotread`, for a screen that is another device's (an iPad, say): white and brightness only.
pub fn read_spot(instrument: u32, ccss: &Option<PathBuf>, cancel: &AtomicBool) -> Result<Reading> {
    let mut a = vec![format!("-c{instrument}"), "-e".to_string()];
    if let Some(c) = ccss {
        a.extend(["-X".to_string(), c.display().to_string()]);
    }
    let r = argyll::run_with("spotread", &a, 4, Some(cancel), |_| {})?;
    let xyz = parse_spot_xyz(&r.lines).context("the colorimeter gave no reading")?;
    Ok(Reading {
        nits: xyz[1],
        xy: solve::xy(xyz),
        uv: solve::uv(xyz),
        duv: solve::duv_from_d65(xyz),
    })
}
