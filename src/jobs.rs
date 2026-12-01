//! The long jobs of a session, run on worker threads: monitor set-up with saved settings, readings, the brightness and
//! white loops, the calibration (with its loader guard and refinement), the check and the install, and undo.
//! Nothing here knows about the window: jobs report through an [`Emit`] closure and return an [`Outcome`].

use crate::{
    ambient,
    analyse::{self, Analysis},
    argyll::{self, Curve, DispcalSpec, ReadOpts},
    changes::{
        Applier, Card, CardShown, ChangeLog, Class, Confirmed, Device, Kept, Plan, Proposal, Rules,
        Snapshot, Value, WriterSet,
    },
    data::{self, Pipeline, Target},
    ddc::{Caps, Ddc, Vcp},
    display::Display,
    loader,
    naming::{DisplayDirs, Naming},
    progress::{Progress, Tracker},
    report::Change,
    results, setup_check,
    solve::{self, WhiteSolve},
    ti3::Ti3,
    undo::Scope,
    uniformity,
    writers::{DdcWriter, LoaderWriter, ProfileWriter, RefreshWriter},
};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::AtomicBool},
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
    /// Download the pinned measuring tools onto the stick (the welcome screen's button).
    GetTools,
    /// One point of the evenness grid.
    Point,
    /// The colorimeter self-check reading.
    Meter,
    /// The room's light, read with the diffuser.
    Ambient,
    /// The read-only look of "Check my setup".
    SetupCheck,
    /// The power test: reads before and after a monitor was switched off.
    PowerTest,
    /// The colorimeter reads a screen's menu-only settings.
    Fingerprint,
    /// One checked change from "Check my setup" or the day and night switch.
    Fix,
    /// A 3D LUT made from the screen's profile (collink and its check).
    Lut,
    /// The HDR measurements: patch window, readings, analysis.
    Hdr,
    /// Readings of a television: patches from this computer, or spot readings of what the TV itself shows.
    Tv,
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
    /// The job needs a white window behind its black patch (on) or not any more (off).
    Surround {
        idx: usize,
        on: bool,
    },
    /// A job has a plan and waits for the person to look at the Changes card: the reply is the card's proof when
    /// they confirm, None when they do not.
    Card(Box<CardAsk>),
}

/// A Changes card waiting for an answer.
pub struct CardAsk {
    pub idx: usize,
    pub card: Card,
    /// The words of the action ("brightness", "colour profile") the card is for.
    pub action: String,
    pub reply: std::sync::mpsc::Sender<Option<CardShown>>,
}

/// How a job gets its Changes card in front of the person. Every change a job makes waits for this.
#[derive(Clone, Default)]
pub enum Gate {
    /// No way to show a card: nothing that needs one can be applied.
    #[default]
    Closed,
    /// The window: the card is shown on screen and the job waits for the answer (or for the stop button).
    Window(Emit, Arc<AtomicBool>),
    /// The command line: the card is printed, and the command's own `--apply` is the confirm button.
    Printed,
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Gate::Closed => "Gate::Closed",
            Gate::Window(..) => "Gate::Window",
            Gate::Printed => "Gate::Printed",
        })
    }
}

impl Gate {
    /// Show one card and wait for the answer.
    fn show(&self, idx: usize, action: &str, card: &Card) -> Result<CardShown> {
        match self {
            Gate::Closed => {
                bail!("there is no way to show the Changes card here, so nothing was changed")
            }
            Gate::Printed => {
                for d in &card.devices {
                    println!("Changes for {}", d.name);
                    for k in &d.kinds {
                        println!("  {}", k.title);
                        for r in &k.rows {
                            match &r.refused {
                                Some(why) => println!("    {}: not allowed ({why})", r.setting),
                                None => println!("    {}: {} -> {}", r.setting, r.before, r.after),
                            }
                        }
                    }
                }
                Ok(card.confirmed())
            }
            Gate::Window(emit, cancel) => {
                let (reply, wait) = std::sync::mpsc::channel();
                emit(Event::Card(Box::new(CardAsk {
                    idx,
                    card: card.clone(),
                    action: action.to_string(),
                    reply,
                })));
                loop {
                    match wait.recv_timeout(std::time::Duration::from_millis(250)) {
                        Ok(Some(shown)) => return Ok(shown),
                        Ok(None) => {
                            bail!("you chose not to make these changes, so nothing was changed")
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                                bail!("stopped");
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            bail!("the card was closed, so nothing was changed")
                        }
                    }
                }
            }
        }
    }
}

/// Plan, show the card, and confirm. The plan is built again after the card is answered and must read exactly as the
/// card showed it (the "before" values included): a setting that moved while the card was open shows a new card.
/// Rows the engine refuses stay on the card; the caller has already dealt with a plan that holds only refusals.
fn approved(
    u: &Unit,
    rules: &Rules,
    set: &mut WriterSet,
    action: &str,
    proposals: &[Proposal],
) -> Result<Confirmed> {
    let texts = data::Texts::load().unwrap_or_else(|_| data::Texts::empty());
    for _ in 0..3 {
        let plan = Plan::build(rules, set, action, &u.device(), proposals.to_vec());
        let card = Card::of(&[&plan], rules, &texts);
        let shown = u.ctx.gate.show(u.idx, action, &card)?;
        let again = Plan::build(rules, set, action, &u.device(), proposals.to_vec());
        if let Ok(c) = again.confirm(&shown) {
            return Ok(c);
        }
    }
    bail!("the settings kept changing while the card was open, so nothing was changed")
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
        /// What the monitor's save did after the loop ("make it stick"); None when nothing was changed.
        kept: Option<Kept>,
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
    /// The measuring tools are on the stick now.
    Tools,
    /// White and grey at one point of the evenness grid.
    Point(uniformity::Reading),
    /// The room's light in lux.
    Ambient(f64),
    /// What "Check my setup" found.
    Checked(Box<setup_check::Report>),
    /// A screen's menu-only settings as measured, and what changed when compared.
    Fingerprint(Box<crate::fingerprint::Done>),
    /// The power test's reading (before the switch-off) or its verdict (after).
    PowerTest(Box<crate::power_test::Done>),
    /// What a checked change did, in plain lines.
    Fixed(Vec<String>),
    /// A finished 3D LUT and its check.
    Lut(Box<crate::lut::Exported>),
    /// The HDR measurements of one screen.
    Hdr(Box<crate::hdr::Measured>),
    /// XYZ readings (cd/m2) of a television, in the order asked for.
    Tv(Vec<[f64; 3]>),
}

/// The changes "Check my setup" and the day and night switch make. Each goes through the safe-change engine.
#[derive(Debug, Clone)]
pub enum Fix {
    /// Set the refresh rate (Hz).
    Refresh(u32),
    /// Load the installed profile's curves into the screen again.
    Curves,
    /// Make this stick profile the screen's own (installing it here first when this computer does not have it).
    Switch(PathBuf),
    /// Install this HDR profile (Windows) and make it the screen's profile while HDR is on. The SDR profile is left
    /// alone.
    HdrProfile(PathBuf),
    /// Put these monitor settings (standard code, value) back to what the kit last set, on one Changes card, and tell
    /// the monitor to keep them ("make it stick").
    PutSettingsBack(Vec<(u8, u32)>),
}

/// What the monitor's save did, as one plain line for a report (None when there is nothing to say).
pub fn kept_line(k: &Kept) -> Option<String> {
    match k {
        Kept::NotNeeded => None,
        Kept::Saved(_) => Some("The monitor was told to keep these settings.".to_string()),
        Kept::Unavailable(why) => Some(format!(
            "The monitor was not told to keep these settings ({why})."
        )),
        Kept::Failed(why) => Some(format!("The monitor did not keep them ({why}).")),
    }
}

/// One checked change: plan, apply with a read-back, log. A change the engine refuses, or the screen does not keep,
/// is an error with its reason; one that would change nothing says so.
pub fn apply_fix(u: &Unit, fix: &Fix) -> Result<Vec<String>> {
    let (action, proposals): (&str, Vec<Proposal>) = match fix {
        Fix::Refresh(hz) => (
            "refresh rate",
            vec![Proposal::set(
                Class::OsRefresh,
                "refresh",
                "Refresh rate",
                Value::Num(*hz),
            )],
        ),
        Fix::Curves => (
            "load the calibration",
            vec![Proposal::set(
                Class::OsProfile,
                "curves",
                "Calibration loaded",
                Value::Switch(true),
            )],
        ),
        Fix::Switch(path) => (
            "switch the profile",
            vec![Proposal::set(
                Class::OsProfile,
                "profile_switch",
                "Colour profile",
                Value::Text(path.display().to_string()),
            )],
        ),
        Fix::HdrProfile(path) => (
            "install the HDR profile",
            vec![Proposal::set(
                Class::OsProfile,
                "hdr_profile",
                "HDR colour profile",
                Value::Text(path.display().to_string()),
            )],
        ),
        Fix::PutSettingsBack(values) => {
            let rules = Rules::load();
            // One group for this run only: the settings go back together, and an undo takes them together.
            let group = format!("restore {}", stamp());
            (
                "put the monitor settings back",
                values
                    .iter()
                    .map(|(code, v)| Proposal::ddc(&rules, *code, *v).linked(&group))
                    .collect(),
            )
        }
    };
    let rules = Rules::load();
    let mut cl = u.log().context("this screen has no folders on the stick")?;
    // Monitor settings need the monitor's own link (and its capability list, which the plan checks every row against).
    let ddc = if matches!(fix, Fix::PutSettingsBack(_)) {
        Some(open_ddc(u)?)
    } else {
        None
    };
    let mut set = u.writers(ddc);
    let plan = Plan::build(&rules, &mut set, action, &u.device(), proposals.clone());
    if let Some(why) = plan.rows.iter().find_map(|r| r.refused.clone()) {
        bail!("{why}");
    }
    if plan.rows.is_empty() {
        return Ok(vec![
            "It was already as asked, so nothing was changed.".into(),
        ]);
    }
    let confirmed = approved(u, &rules, &mut set, action, &proposals)?;
    // A fix has a session of its own: finishing it must not make the rest of the visit (gains, brightness set earlier)
    // look finished to the start-up check.
    let session = format!("{} fix {}", u.ctx.session, stamp());
    let mut ap = Applier::new(&mut cl, &mut set, &session, action, &u.device())?;
    let out = ap.apply(confirmed);
    if let Some(s) = out.stopped {
        bail!("{}: {}", s.label, s.why);
    }
    // A plan with no row set by measuring is kept by `apply` itself; its result is told here.
    let kept = ap.kept.take();
    // This change is final: quitting now is not a crash.
    cl.complete_session(&session)?;
    let mut lines = vec![format!("Done: {action}.")];
    if let Some(k) = &kept {
        let line = kept_line(k);
        if let Kept::Failed(why) = k {
            bail!("{action} was done, but the monitor did not keep it: {why}");
        }
        lines.extend(line);
    }
    Ok(lines)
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
    /// The `-Q` observer for this screen's readings; None is the colorimeter's own (CIE 1931, 2 degrees).
    pub observer: Option<String>,
    /// This screen's working folder for one run. Always a real folder: a job never writes into the current folder.
    pub run_dir: PathBuf,
    /// The monitor data file's `ddc_allowed`.
    pub allowed: Option<Vec<u8>>,
    pub caps: Option<Caps>,
    /// Send "Save Current Settings" after this monitor's changes (the strategy of `persist::resolve`).
    pub save: bool,
    pub gains: GainRules,
    pub ctx: Ctx,
}

/// The names and folders a job writes under: the screen's friendly name, its stick folders, the visit and the target.
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    /// The friendly name people see.
    pub name: String,
    /// Internal key of the screen (never shown).
    pub key: String,
    /// `Displays/<Name>/{Profiles,Backups,Reports}`; None for a screen that is not calibrated here.
    pub dirs: Option<DisplayDirs>,
    /// The visit (one start of the program): changes made in it are one session in the change log.
    pub session: String,
    /// The target's title, for the profile's name.
    pub target: String,
    /// How this job gets the Changes card confirmed.
    pub gate: Gate,
    /// Why this screen's curve is not the one that was asked for (a MacBook Air is always 2.2, a MacBook Pro's 2.4
    /// goes through its preset): the Changes card of its profile says so.
    pub tone_note: Option<String>,
    /// Where the meter sits and what covers the rest of the screen.
    pub place: Place,
}

/// Where the patches are drawn (where the meter was found), whether the kit's own surround covers the rest of the
/// screen (so Argyll's black fill is off), and whether the screen is a television (slower settle times).
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub patch: (f64, f64, f64),
    pub surround: bool,
    pub tv: bool,
}

impl Default for Place {
    fn default() -> Self {
        Place {
            patch: argyll::PATCH_CENTRE,
            surround: false,
            tv: false,
        }
    }
}

impl Place {
    /// Reading options at the meter's place.
    pub fn opts(&self, observer: &Option<String>) -> ReadOpts {
        ReadOpts {
            position: (self.patch.0, self.patch.1),
            fill_black: !self.surround,
            tv: self.tv,
            observer: observer.clone(),
            ..ReadOpts::default()
        }
    }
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
    /// The stick file the finished profile is saved as: `Displays/<Name>/Profiles/<Name> · <Target> · <date>.icm`
    /// (" 2", " 3" when that name is taken on the stick or already in the system's colour folder, so nothing the
    /// person had is ever overwritten).
    fn profile_target_path(&self) -> Result<PathBuf> {
        let nm = Naming::load();
        let dirs = self
            .ctx
            .dirs
            .as_ref()
            .context("this screen has no folders")?;
        let dir = dirs.profiles();
        fs::create_dir_all(&dir)?;
        let stem = nm.profile_stem(&self.ctx.name, &self.ctx.target, today(), false);
        let name = unique_profile_name(&nm, &dir, &stem);
        Ok(dir.join(name))
    }

    /// The profile's title in plain ASCII for the colour tools' command line (they cannot take the middle dot; the
    /// full title is written into the finished file by the program itself, `profile::set_description`).
    fn profile_description(&self) -> String {
        Naming::load().profile_title(&self.ctx.name, &self.ctx.target, today(), true)
    }

    /// The device the change log and the card name.
    pub fn device(&self) -> Device {
        Device {
            key: format!("{}#{}", self.ctx.key, self.display.instance),
            name: self.ctx.name.clone(),
        }
    }

    /// The change log of this screen, when it has folders.
    pub fn log(&self) -> Option<ChangeLog> {
        self.ctx.dirs.as_ref().map(ChangeLog::for_display)
    }

    /// The writers for this screen: its monitor (when DDC opens), profile, loader and refresh rate.
    fn writers(&self, ddc: Option<Ddc>) -> WriterSet {
        let mut set = WriterSet::new();
        // While HDR is on, many monitors lock their own menu and the SDR loops would read the wrong thing, so no
        // monitor writer is given out: every monitor change on this screen is refused until HDR is off.
        let ddc = ddc.filter(|_| !crate::hdr::hdr_on_now(&self.display));
        if let Some(ddc) = ddc {
            set = set.with(DdcWriter::new(ddc, self.allowed.clone(), self.save));
        }
        set.with(ProfileWriter {
            display: self.display.clone(),
            argyll_no: Some(self.argyll_no),
            sdr_guard: None,
            notes: Vec::new(),
        })
        .with(LoaderWriter)
        .with(RefreshWriter::for_display(&self.display))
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
    /// How many settings the snapshot saved.
    pub saved: usize,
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

// Finding the screens.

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

// Monitor set-up.

/// Open the monitor's DDC link, read what it lists and save the settings that may be changed, in `backup.json`.
pub fn setup(u: &Unit, monitor_name: &str) -> Result<DdcInfo> {
    u.require_run_dir()?;
    let run = results::RunDir {
        path: u.run_dir.clone(),
    };
    let mut info = DdcInfo::default();
    let mut ddc_open: Option<Ddc> = None;
    if u.display.built_in {
        info.unavailable = Some("note_built_in_no_ddc");
    } else {
        let opened = open_link(u).and_then(|mut ddc| {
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
                info.brightness = ddc.read(0x10).ok();
                info.caps = Some(caps);
                ddc.caps.clone_from(&info.caps);
                ddc_open = Some(ddc);
            }
        }
    }
    // Step 1 of the safe-change engine: every readable setting (monitor, current profile, loader, refresh rate),
    // saved with a time stamp before anything is changed. A failed save stops the screen here.
    let rules = Rules::load();
    let mut set = u.writers(ddc_open);
    let snap = Snapshot::take(&rules, "calibration", &u.device(), &mut set);
    let dirs = u
        .ctx
        .dirs
        .as_ref()
        .context("this screen has no folders on the stick")?;
    dirs.create()?;
    let file = snap.save(dirs, &Naming::load()).with_context(|| {
        format!(
            "cannot save the settings before changing anything in {} (is the stick full or read-only?)",
            dirs.root.display()
        )
    })?;
    info.saved = snap.settings.len();
    let _ = run.log(&format!(
        "set up {monitor_name}: {} settings saved to {}",
        info.saved,
        file.display()
    ));
    Ok(info)
}

/// The monitor's link, opened on the screen found again by its key: a renumbered display must not lend its link to
/// another monitor, and a screen that is gone is an error.
fn open_link(u: &Unit) -> Result<Ddc> {
    let list = crate::display::list()?;
    let nm = Naming::load();
    let fresh = nm
        .find(&list, &nm.screen_key(&u.display), &u.display.instance)
        .context("this screen is not connected now")?;
    Ddc::open(fresh)
}

fn open_ddc(u: &Unit) -> Result<Ddc> {
    let mut d = open_link(u)?;
    d.caps = u.caps.clone();
    if d.caps.is_none() {
        d.load_caps()?;
    }
    Ok(d)
}

// Readings.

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
        ..u.ctx.place.opts(&u.observer)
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

/// One white patch through whatever the screen shows now (its profile's curve and its settings as they are): the
/// reading of the colorimeter self-check, which compares a calibrated screen with its saved reference.
pub fn read_white_now(u: &Unit, cancel: &AtomicBool) -> Result<Reading> {
    white_reading(&run_measure(
        u,
        "white",
        &read_opts(u, false)?,
        cancel,
        |_| {},
    )?)
}

/// White and 50% grey at one point of the evenness grid: the patch is drawn at (`ho`, `vo`) and the colorimeter has
/// been placed there by hand.
pub fn read_point(
    u: &Unit,
    cfg: &uniformity::Config,
    at: (f64, f64),
    cancel: &AtomicBool,
) -> Result<uniformity::Reading> {
    let opts = ReadOpts {
        position: at,
        patch_size: cfg.patch_scale,
        observer: u.observer.clone(),
        ..ReadOpts::default()
    };
    let t = run_measure(u, "uniformity", &opts, cancel, |_| {})?;
    uniformity::Reading::from_ti3(&t, cfg.levels)
}

/// Patches this computer shows on a television, each a window of Argyll's scale `scale` on black. A white patch is read
/// as well, because `dispread` scales a measurement by the white it finds; only the asked-for ones are returned.
pub fn read_tv(
    u: &Unit,
    rgbs: &[[f64; 3]],
    scale: f64,
    cancel: &AtomicBool,
) -> Result<Vec<[f64; 3]>> {
    u.require_run_dir()?;
    let stem = format!("tv-{}", stamp());
    let src = u.run_dir.join(format!("{stem}-patches.ti1"));
    let mut t = String::from(
        "CTI1\n\nDESCRIPTOR \"TV patches\"\nKEYWORD \"COLOR_REP\"\nCOLOR_REP \"RGB\"\n\nNUMBER_OF_FIELDS 4\nBEGIN_DATA_FORMAT\nSAMPLE_ID RGB_R RGB_G RGB_B\nEND_DATA_FORMAT\n\n",
    );
    t.push_str(&format!("NUMBER_OF_SETS {}\nBEGIN_DATA\n", rgbs.len() + 1));
    for (i, c) in rgbs.iter().chain([&[100.0; 3]]).enumerate() {
        t.push_str(&format!("{} {:.4} {:.4} {:.4}\n", i + 1, c[0], c[1], c[2]));
    }
    t.push_str("END_DATA\n");
    fs::write(&src, t).with_context(|| format!("cannot write {}", src.display()))?;
    let base = u.run_dir.join(&stem);
    let opts = ReadOpts {
        patch_size: scale,
        observer: u.observer.clone(),
        ..ReadOpts::default()
    };
    argyll::measure(
        &argyll::Measurement {
            display: u.argyll_no,
            instrument: u.instrument,
            ccss: &u.ccss,
            ti1: &src,
            base: &base,
            opts: &opts,
        },
        Some(cancel),
        &mut |_l: &str| {},
    )?;
    let t3 = Ti3::read(&base.with_extension("ti3"))?;
    if t3.patches.len() < rgbs.len() {
        bail!(
            "the colorimeter returned {} of {} readings",
            t3.patches.len(),
            rgbs.len()
        );
    }
    Ok(t3.patches.iter().take(rgbs.len()).map(|p| p.xyz).collect())
}

/// One spot reading from the `spotread` kept open for the television's live meter (started on the first reading).
pub fn read_tv_spot(
    u: &Unit,
    slot: &Arc<Mutex<Option<crate::tv::live::LiveSpot>>>,
) -> Result<Vec<[f64; 3]>> {
    let mut g = slot
        .lock()
        .map_err(|_| anyhow::anyhow!("the colorimeter session was left in a bad state"))?;
    if g.is_none() {
        *g = Some(crate::tv::live::LiveSpot::start(
            u.instrument,
            &u.ccss,
            &u.observer,
        )?);
    }
    let spot = g.as_mut().context("no colorimeter session")?;
    match spot.read(std::time::Duration::from_secs(90)) {
        Ok(xyz) => Ok(vec![xyz]),
        Err(e) => {
            // A tool that stopped or lost its prompt is started fresh next time.
            if let Some(s) = g.take() {
                s.stop();
            }
            Err(e)
        }
    }
}

/// The quick patch set: white, black, greys and primaries, with the measurement and its analysis. `linear` measures
/// through no curve (the white loop); otherwise the screen is read as it looks now.
pub fn read_quick(
    u: &Unit,
    linear: bool,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<(Ti3, Analysis)> {
    read_set(u, "quick", "stage_quick", linear, cancel, emit)
}

/// The screen exactly as found, on the verification's patch set: no monitor change yet and the curves as loaded, so
/// the report compares like with like. Kept as `before.ti3` in the run folder.
pub fn read_before(u: &Unit, cancel: &AtomicBool, emit: &Emit) -> Result<(Ti3, Analysis)> {
    let (t, a) = read_set(u, "verify", "stage_before", false, cancel, emit)?;
    if let Some(src) = newest_read(&u.run_dir, "read-verify-") {
        let _ = std::fs::copy(src, u.run_dir.join("before.ti3"));
    }
    Ok((t, a))
}

fn newest_read(dir: &Path, prefix: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "ti3")
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
        })
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn read_set(
    u: &Unit,
    set: &str,
    stage: &str,
    linear: bool,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<(Ti3, Analysis)> {
    let total = patch_count(&data::patches(set)).unwrap_or(14).max(1);
    let mut n = 0u32;
    let t = run_measure(u, set, &read_opts(u, linear)?, cancel, |l| {
        if crate::progress::parse_patch_line(&l.to_lowercase()).is_some() {
            n += 1;
            emit(Event::Progress {
                idx: u.idx,
                progress: Progress {
                    stage: stage.into(),
                    readings: n,
                    fraction: n as f32 / total as f32,
                    note: String::new(),
                },
            });
        }
    })?;
    let a = analyse::analyse(&t)?;
    Ok((t, a))
}

/// NUMBER_OF_SETS of a `.ti1`.
pub fn patch_count(ti1: &Path) -> Option<u32> {
    std::fs::read_to_string(ti1)
        .ok()?
        .lines()
        .find_map(|l| l.trim().strip_prefix("NUMBER_OF_SETS"))
        .and_then(|v| v.trim().parse().ok())
}

/// White in a small window on black (`scale` is Argyll's `-P` size), through the curves the screen shows now.
pub fn read_white_window(u: &Unit, scale: f64, cancel: &AtomicBool) -> Result<f64> {
    let opts = ReadOpts {
        patch_size: scale,
        observer: u.observer.clone(),
        ..Default::default()
    };
    let t = run_measure(u, "white", &opts, cancel, |_| {})?;
    Ok(t.find(100.0, 100.0, 100.0).context("no white patch")?.xyz[1])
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
        observer: u.observer.clone(),
        ..Default::default()
    };
    let t = run_measure(u, "bw", &opts, cancel, |_| {})?;
    let k = t.find(0.0, 0.0, 0.0).context("no black patch")?;
    Ok(k.xyz[1])
}

// Loops that change the monitor.

fn gain_codes() -> [u8; 3] {
    [0x16, 0x18, 0x1A]
}

/// Read one monitor setting through the engine's monitor writer.
fn ddc_read(set: &mut WriterSet, code: u8) -> Result<Vcp> {
    let w = set
        .get(Class::MonitorDdc)
        .context("this monitor has no DDC link")?;
    let (v, max) = w.read(&format!("ddc:0x{code:02X}"))?;
    match v {
        Value::Num(cur) => Ok(Vcp {
            cur,
            max: max.unwrap_or(cur),
        }),
        other => bail!("unexpected value {other:?} for monitor code 0x{code:02X}"),
    }
}

/// Show the Changes card for the proposals, and start applying them once it is confirmed. A row the engine refuses,
/// or a change the device does not keep, stops the step with the reason.
fn start_applier<'a>(
    log: &'a mut ChangeLog,
    set: &'a mut WriterSet,
    u: &Unit,
    action: &str,
    proposals: Vec<Proposal>,
) -> Result<Applier<'a>> {
    let rules = Rules::load();
    let plan = Plan::build(&rules, set, action, &u.device(), proposals.clone());
    if let Some(why) = plan.rows.iter().find_map(|r| {
        r.refused
            .as_ref()
            .map(|w| format!("{}: {w}", r.proposal.label))
    }) {
        bail!("{why}");
    }
    let confirmed = approved(u, &rules, set, action, &proposals)?;
    let mut ap = Applier::new(log, set, &u.ctx.session, action, &u.device())?;
    let out = ap.apply(confirmed);
    if let Some(s) = out.stopped {
        bail!("{} was not kept: {}", s.label, s.why);
    }
    Ok(ap)
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// The folder the system loads colour profiles from, when this system has one the program installs into.
fn system_profiles_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return crate::profile::color_dir().ok();
    #[cfg(target_os = "macos")]
    return crate::colorsync::profiles_dir().ok();
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

/// A profile file name that is free on the stick and in the system's colour folder.
fn unique_profile_name(nm: &Naming, dir: &Path, stem: &str) -> String {
    let sys = system_profiles_dir();
    let mut dirs: Vec<&Path> = vec![dir];
    if let Some(s) = &sys {
        dirs.push(s);
    }
    nm.unique_file(&dirs, stem, "icm")
}

/// Step brightness (code 0x10) until the white reading is inside the band.
pub fn set_brightness(
    u: &Unit,
    goal_nits: f64,
    pipe: &Pipeline,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<Outcome> {
    let rules = Rules::load();
    let mut log = u.log().context("this screen has no folders on the stick")?;
    let mut set = u.writers(Some(open_ddc(u)?));
    let start = ddc_read(&mut set, 0x10)?;
    // The card: brightness, set by measuring within its range. A session that dies after this is offered the put-back.
    let proposals = vec![Proposal::ddc(&rules, 0x10, start.cur).adjusted(0, start.max)];
    let mut ap = start_applier(&mut log, &mut set, u, "brightness", proposals)?;
    let mut cur = start.cur;
    let mut last: Option<Reading> = None;
    let mut reached = false;
    let mut note = None;
    let looped: Result<()> = (|| {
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
            ap.adjust("ddc:0x10", want)?;
            cur = want;
        }
        Ok(())
    })();
    if let Err(e) = looped {
        ap.abort();
        return Err(e);
    }
    let kept = Some(ap.finish());
    Ok(Outcome::Adjusted {
        reading: last,
        reached,
        changes: vec![Change {
            what: "Brightness".into(),
            old: start.cur.to_string(),
            new: cur.to_string(),
        }],
        note,
        kept,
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
    let rules = Rules::load();
    let mut log = u.log().context("this screen has no folders on the stick")?;
    let mut set = u.writers(Some(open_ddc(u)?));
    // On some monitors the gains do nothing outside one colour preset: say so before writing anything.
    if let Some(need) = u.gains.need_preset
        && ddc_read(&mut set, 0x14)?.cur != need
    {
        return Ok(Outcome::Adjusted {
            reading: None,
            reached: false,
            changes: vec![],
            note: Some("white_needs_preset".to_string()),
            kept: None,
        });
    }
    let start: Vec<Vcp> = gain_codes()
        .iter()
        .map(|c| ddc_read(&mut set, *c))
        .collect::<Result<_>>()?;
    let max_of = |i: usize| f64::from(start[i].max.max(1));
    // A gain only goes down from where it started, or up to the normal value the data file names: a gain above
    // its normal level clips that colour.
    let ceiling: Vec<u32> = start
        .iter()
        .map(|v| v.cur.max(u.gains.nominal.unwrap_or(0)).min(v.max))
        .collect();
    // The card: the three gains, linked (they are put back together), each set by measuring up to its ceiling.
    // One group name for this run only, so putting these back never pulls in an earlier run's gains.
    let group = format!("white {}", stamp());
    let proposals: Vec<Proposal> = gain_codes()
        .iter()
        .enumerate()
        .map(|(i, c)| {
            Proposal::ddc(&rules, *c, start[i].cur)
                .adjusted(0, ceiling[i])
                .linked(&group)
        })
        .collect();
    let mut ap = start_applier(&mut log, &mut set, u, "white balance", proposals)?;
    let limits: [f64; 3] = std::array::from_fn(|i| 100.0 * f64::from(ceiling[i]) / max_of(i));
    let mut gains: Vec<f64> = (0..3)
        .map(|i| 100.0 * f64::from(start[i].cur) / max_of(i))
        .collect();
    let mut cur: Vec<u32> = start.iter().map(|v| v.cur).collect();
    let (mut last, mut reached, mut note) = (None, false, None);
    // The error before the first write, to tell gains that do nothing from gains that work.
    let mut first_error: Option<f64> = None;
    let (mut wrote, mut effect_seen) = (false, false);
    // How strongly each gain acts on this monitor: the data's figure to start with, then what each move showed.
    // Monitors differ a lot here; with the wrong figure every round covers only a part of what is left.
    let mut exps = [pipe.white_gain_exponent; 3];
    // The gains before the last write and how much of each colour the white needed then.
    let mut before_move: Option<([f64; 3], [f64; 3])> = None;
    // The best distance so far and the rounds since it got better: the loop ends when it no longer does.
    let (mut best, mut stalled) = (f64::MAX, 0u32);
    let looped: Result<()> = (|| {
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
                        let _ = ap.adjust(&format!("ddc:0x{code:02X}"), start[i].cur);
                        cur[i] = start[i].cur;
                    }
                }
                note = Some("white_gains_ignored".to_string());
                break;
            }
            // The first big write made a difference, so the gains act on this monitor.
            effect_seen |= wrote;
            first_error.get_or_insert(error);
            // Two rounds in a row no closer than the best: this is as close as the gains bring it.
            if error < best * 0.95 {
                best = error;
                stalled = 0;
            } else {
                stalled += 1;
                if stalled >= 2 {
                    break;
                }
            }
            // The next gains are worked out from where the gains are now.
            let now = [gains[0], gains[1], gains[2]];
            let mut solved = solve::white_solve_with(&t, now, exps, None, goal_xy, limits)?;
            // What the last move really did tells how strongly each gain acts; the next move uses that, so a
            // first move that fell short is followed by one that goes the rest of the way.
            if let Some((g0, need0)) = before_move {
                let mut learned = false;
                for i in 0..3 {
                    if let Some(e) =
                        solve::learned_exponent(g0[i], now[i], need0[i], solved.scale[i])
                    {
                        exps[i] = e;
                        learned = true;
                    }
                }
                if learned {
                    solved = solve::white_solve_with(&t, now, exps, None, goal_xy, limits)?;
                }
            }
            before_move = Some((now, solved.scale));
            let next = solved.next;
            let mut big_move = false;
            for (i, code) in gain_codes().iter().enumerate() {
                let value =
                    ((f64::from(next[i]) / 100.0 * max_of(i)).round() as u32).min(ceiling[i]);
                if value != cur[i] {
                    big_move |= f64::from(value.abs_diff(cur[i])) >= 0.03 * max_of(i);
                    ap.adjust(&format!("ddc:0x{code:02X}"), value)?;
                    cur[i] = value;
                }
                gains[i] = 100.0 * f64::from(value) / max_of(i);
            }
            wrote = big_move;
        }
        Ok(())
    })();
    if let Err(e) = looped {
        ap.abort();
        return Err(e);
    }
    let names = ["Red", "Green", "Blue"];
    // The loop is over: make it stick.
    let kept = Some(ap.finish());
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
        kept,
    })
}

// Calibrate.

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
    let guard = pause_loader(u, "calibration");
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
        observer: u.observer.clone(),
        white_xy: goal.white_xy,
        curve: goal.curve.clone(),
        nits: goal.nits,
        quality: pipe.quality,
        out_base: base.clone(),
        profile: Some(profile.clone()),
        description: Some(u.profile_description()),
        patch: u.ctx.place.patch,
        fill_black: !u.ctx.place.surround,
        tv: u.ctx.place.tv,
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
            &argyll::dispcal_update_args(
                u.argyll_no,
                u.instrument,
                &u.ccss,
                &u.observer,
                pipe.quality,
                u.ctx.place.patch,
                &base,
            ),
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
    // The finished profile has its friendly name (`<Name> · <Target> · <date>.icm`) in the screen's Profiles folder;
    // the working copies keep theirs. Its title, which the system shows, gets the same friendly form.
    let finished = u.profile_target_path()?;
    fs::copy(&current, &finished)
        .with_context(|| format!("cannot write {}", finished.display()))?;
    let title = Naming::load().profile_title(&u.ctx.name, &u.ctx.target, today(), false);
    if let Err(e) = crate::profile::set_description(&finished, &title) {
        let _ = log.log(&format!("profile title kept in plain letters ({e:#})"));
    }
    Ok((finished, base.with_extension("cal")))
}

// Verify and install.

/// The program's own check (never dispcal's): measure the verification patches with the new calibration applied,
/// then install the profile for the current user and switch the loader back on.
pub fn verify_and_install(
    u: &Unit,
    profile: &Path,
    cal: &Path,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<(Analysis, bool, bool)> {
    let analysis = {
        let guard = pause_loader(u, "check");
        if guard.not_paused {
            emit(Event::Note {
                idx: u.idx,
                key: "note_loader_not_paused",
            });
        }
        let opts = ReadOpts {
            cal: Some(cal.to_path_buf()),
            ..u.ctx.place.opts(&u.observer)
        };
        let total = patch_count(&data::patches("verify")).unwrap_or(87).max(1);
        let mut n = 0u32;
        let t = run_measure(u, "verify", &opts, cancel, |l| {
            if crate::progress::parse_patch_line(&l.to_lowercase()).is_some() {
                n += 1;
                emit(Event::Progress {
                    idx: u.idx,
                    progress: Progress {
                        stage: "stage_verify".into(),
                        readings: n,
                        fraction: n as f32 / total as f32,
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
    // The install goes through the safe-change engine: the plan refuses a profile whose name is already in the
    // system's colour folder (the person's own, or another screen's), which is then left alone and the report says
    // it was not switched on. Otherwise it is installed, read back, and logged with the profile it replaced.
    let rules = Rules::load();
    let mut cl = u.log().context("this screen has no folders on the stick")?;
    let mut set = u.writers(None);
    let mut proposal = Proposal::set(
        Class::OsProfile,
        "profile",
        "Colour profile",
        Value::Text(profile.display().to_string()),
    );
    proposal.note = u.ctx.tone_note.clone();
    let proposals = vec![proposal];
    let plan = Plan::build(
        &rules,
        &mut set,
        "colour profile",
        &u.device(),
        proposals.clone(),
    );
    let mut installed = false;
    if let Some(why) = plan.rows.iter().find_map(|r| r.refused.clone()) {
        let _ = log.log(&format!("not installed: {why}"));
    } else {
        let confirmed = approved(u, &rules, &mut set, "colour profile", &proposals)?;
        let mut ap = Applier::new(
            &mut cl,
            &mut set,
            &u.ctx.session,
            "colour profile",
            &u.device(),
        )?;
        let out = ap.apply(confirmed);
        match out.stopped {
            None => {
                installed = !out.applied.is_empty();
                let _ = log.log(&format!("installed {}", profile.display()));
            }
            Some(s) => {
                let _ = log.log(&format!("the profile was not kept: {}", s.why));
                bail!(
                    "the colour profile was not kept by the system ({}). Use Undo to put the earlier one back.",
                    s.why
                );
            }
        }
    }
    let loader_off = loader::state() == Some(false);
    if installed {
        // Quitting from here on is not a crash: start-up offers only a loader that is still off.
        let _ = cl.complete_session(&u.ctx.session);
    }
    Ok((analysis, installed, loader_off))
}

// Undo.

/// Which of a screen's logged changes the finish screen's undo covers. It is limited to this visit and this screen:
/// earlier calibrations of the screen stay as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoWhat {
    /// The monitor's own settings.
    Settings,
    /// The colour profile.
    Profile,
}

impl UndoWhat {
    pub fn scope(self, u: &Unit) -> Scope {
        Scope::Visit {
            visit: u.ctx.session.clone(),
            device: u.device().key,
            class: Some(match self {
                UndoWhat::Settings => Class::MonitorDdc,
                UndoWhat::Profile => Class::OsProfile,
            }),
        }
    }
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

/// Put back what the sheet for `scope` lists (linked changes together, newest first). The person has held the sheet's
/// confirm button for `held_ms` (the window measures it; the hold is checked here again). Each row is put back and
/// read back; a row that cannot be put back is reported and the rest carry on. Err only when nothing can be tried.
pub fn undo_run(u: &Unit, scope: &Scope, held_ms: u32) -> Result<UndoReport> {
    let log = u.log().context("this screen has no folders on the stick")?;
    undo_log(u, log, scope, held_ms)
}

/// The same for a change log opened from a path (the start-up recovery, which has the log but not the screen's
/// folders).
pub fn undo_log(u: &Unit, mut log: ChangeLog, scope: &Scope, held_ms: u32) -> Result<UndoReport> {
    let rules = Rules::load();
    let texts = data::Texts::load().unwrap_or_else(|_| data::Texts::empty());
    let sheet = crate::undo::UndoSheet::build(&log, scope, &texts);
    let mut rep = UndoReport::default();
    if sheet.is_empty() {
        return Ok(rep);
    }
    let proof = crate::undo::Deliberate::held(held_ms, &rules)
        .context("an undo needs the confirm button to be held")?;
    let plan = sheet.confirm(proof);
    // The monitor link is opened only when the sheet holds a monitor setting (its capability read takes seconds).
    let wants_ddc = plan
        .ids
        .iter()
        .filter_map(|id| log.get(*id))
        .any(|e| e.class == Class::MonitorDdc);
    let ddc = if wants_ddc && !u.display.built_in {
        open_ddc(u).ok()
    } else {
        None
    };
    let mut set = u.writers(ddc);
    let mut ap = Applier::new(&mut log, &mut set, &u.ctx.session, "undo", &u.device())?;
    let out = ap.put_back(&plan.ids);
    for row in sheet.rows.iter().filter(|w| out.done.contains(&w.id)) {
        rep.done.push(format!(
            "{}: {} is back to {}",
            row.device, row.label, row.back_to
        ));
    }
    for (id, why) in &out.failed {
        let label = sheet
            .rows
            .iter()
            .find(|w| w.id == *id)
            .map_or(String::new(), |w| format!("{}: {}", w.device, w.label));
        rep.failed.push(format!("{label} was not put back ({why})"));
    }
    if let Some(k) = &out.kept
        && let Some(line) = kept_line(k)
    {
        match k {
            Kept::Failed(_) => rep.failed.push(line),
            _ => rep.done.push(line),
        }
    }
    // A loader this program paused and could not switch back is also put right through the administrator step by
    // the finish screen's shield button; nothing more is tried here.
    Ok(rep)
}

/// Switch a put-back row on again ("Redo"). The card for the row has been shown and confirmed (`shown`).
pub fn redo_run(u: &Unit, id: u64, shown: &CardShown) -> Result<Vec<String>> {
    let mut log = u.log().context("this screen has no folders on the stick")?;
    let wants_ddc = log
        .get(id)
        .is_some_and(|e| e.class == Class::MonitorDdc && !u.display.built_in);
    let ddc = if wants_ddc { open_ddc(u).ok() } else { None };
    let mut set = u.writers(ddc);
    let mut ap = Applier::new(&mut log, &mut set, &u.ctx.session, "redo", &u.device())?;
    ap.redo(id, shown)?;
    Ok(vec!["It is switched on again.".to_string()])
}

/// Show one side of an applied change on the screen ("Something looks wrong?"); the log remembers a preview left on
/// "before" so a later start can put "how it is now" back.
pub fn preview_run(u: &Unit, id: u64, side: crate::changes::Side) -> Result<Vec<String>> {
    let mut log = u.log().context("this screen has no folders on the stick")?;
    let wants_ddc = log
        .get(id)
        .is_some_and(|e| e.class == Class::MonitorDdc && !u.display.built_in);
    let ddc = if wants_ddc { open_ddc(u).ok() } else { None };
    let mut set = u.writers(ddc);
    let mut ap = Applier::new(&mut log, &mut set, &u.ctx.session, "preview", &u.device())?;
    ap.preview(id, side)?;
    Ok(vec![match side {
        crate::changes::Side::Before => "The screen shows how it was.".to_string(),
        crate::changes::Side::After => "The screen shows how it is now.".to_string(),
    }])
}

/// Put "how it is now" back on a screen that a before/after look was left showing "how it was" (start-up recovery).
pub fn show_after(u: &Unit, mut log: ChangeLog, id: u64) -> Result<Vec<String>> {
    let wants_ddc = log
        .get(id)
        .is_some_and(|e| e.class == Class::MonitorDdc && !u.display.built_in);
    let ddc = if wants_ddc { open_ddc(u).ok() } else { None };
    let mut set = u.writers(ddc);
    let mut ap = Applier::new(&mut log, &mut set, &u.ctx.session, "preview", &u.device())?;
    ap.preview(id, crate::changes::Side::After)?;
    Ok(vec!["The screen shows how it is now again.".to_string()])
}

/// Pause the Windows calibration loader for a job, logged as a temporary change that is switched back when the guard
/// is dropped.
fn pause_loader(u: &Unit, action: &str) -> loader::LoaderGuard {
    loader::LoaderGuard::pause(u.ctx.dirs.as_ref().map(|d| loader::PauseLog {
        log: d.backups().join(crate::changes::LOG_FILE),
        session: u.ctx.session.clone(),
        action: action.to_string(),
        device: u.device(),
    }))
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
    let why = match argyll::run(
        "dispwin",
        &[format!("-d{}", u.argyll_no), "-L".to_string()],
        0,
        |_| {},
    ) {
        Ok(r) if r.ok() => return,
        Ok(_) => "the colour tools could not load them".to_string(),
        Err(e) => format!("{e:#}"),
    };
    // Said where the person can read it: the run's own log, and the screen's console.
    let line = format!(
        "WARNING: the screen's calibration could not be loaded again after the run stopped ({why}); use \"Check my setup\" to load it"
    );
    eprintln!("{line}");
    if !u.run_dir.as_os_str().is_empty() {
        let _ = results::RunDir {
            path: u.run_dir.clone(),
        }
        .log(&line);
    }
}

// Requests.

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
    /// The report's "before": the verification's patches on the screen as found.
    Before(Unit, Pipeline),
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
        scope: Scope,
        /// How long the confirm button was held (see `undo::Deliberate`).
        held_ms: u32,
    },
    /// Switch a put-back change on again, after its card was confirmed.
    Redo {
        unit: Unit,
        id: u64,
        shown: CardShown,
    },
    /// Show one side of an applied change on the screen.
    Preview {
        unit: Unit,
        id: u64,
        side: crate::changes::Side,
    },
    EnableLoader,
    GetTools,
    /// One point of the evenness grid; the patch is drawn at `at` (0 to 1 across, 0 to 1 down).
    Point {
        unit: Unit,
        cfg: uniformity::Config,
        at: (f64, f64),
    },
    /// The colorimeter self-check: white as the screen shows it now.
    Meter(Unit),
    /// The room's light with the diffuser (colorimeter number from Argyll).
    Ambient {
        instrument: u32,
        cfg: ambient::Config,
    },
    /// Read-only look at the screens; each is found again by key when the job runs.
    SetupCheck {
        screens: Vec<setup_check::Screen>,
    },
    /// Read the screen's menu-only settings by measuring; `store` keeps the result as the reference.
    Fingerprint {
        unit: Unit,
        hints: crate::fingerprint::Hints,
        store: bool,
    },
    /// The power test: read how everything is now before the monitor is switched off (`before`), or read again
    /// afterwards and say what was kept and what was lost. Reads only, and learns into `Displays/persist.json`.
    PowerTest {
        screens: Vec<setup_check::Screen>,
        phase: crate::power_test::Phase,
    },
    /// One checked change.
    Fix {
        unit: Unit,
        fix: Fix,
    },
    /// Make a 3D LUT from a screen's measured profile (changes nothing on any screen).
    Lut {
        idx: usize,
        spec: crate::lut::Spec,
        profile: PathBuf,
        cal: Option<PathBuf>,
        work: PathBuf,
        out: PathBuf,
        stem: String,
    },
    /// Measure a screen in HDR with the program's own patch window.
    Hdr {
        unit: Unit,
        plan: crate::hdr::Plan,
    },
    /// Read patches this computer shows on the television (`dispread`): each colour in percent of full, in a window of
    /// Argyll's scale `scale`.
    TvPatches {
        unit: Unit,
        rgbs: Vec<[f64; 3]>,
        scale: f64,
    },
    /// One spot reading of what the television shows by itself (a USB stick, its own generator), through one
    /// `spotread` that stays open between readings.
    TvSpot {
        unit: Unit,
        slot: Arc<Mutex<Option<crate::tv::live::LiveSpot>>>,
    },
}

impl Request {
    pub fn job(&self) -> Job {
        match self {
            Request::Detect => Job::Detect,
            Request::Instruments => Job::Instruments,
            Request::Setup { .. } => Job::Setup,
            Request::Read(_) | Request::Spot(_) => Job::Read,
            Request::Quick(..) | Request::Before(..) => Job::Quick,
            Request::Black { fill: true, .. } => Job::DimmingBlack,
            Request::Black { .. } => Job::DimmingWhite,
            Request::Brightness { .. } => Job::Brightness,
            Request::White { .. } => Job::White,
            Request::Calibrate { .. } => Job::Calibrate,
            Request::Verify { .. } => Job::Verify,
            Request::Undo { .. } | Request::Redo { .. } | Request::Preview { .. } => Job::Undo,
            Request::EnableLoader => Job::EnableLoader,
            Request::GetTools => Job::GetTools,
            Request::Point { .. } => Job::Point,
            Request::Meter(_) => Job::Meter,
            Request::Ambient { .. } => Job::Ambient,
            Request::SetupCheck { .. } => Job::SetupCheck,
            Request::PowerTest { .. } => Job::PowerTest,
            Request::Fingerprint { .. } => Job::Fingerprint,
            Request::Fix { .. } => Job::Fix,
            Request::Lut { .. } => Job::Lut,
            Request::Hdr { .. } => Job::Hdr,
            Request::TvPatches { .. } | Request::TvSpot { .. } => Job::Tv,
        }
    }

    pub fn idx(&self) -> usize {
        match self {
            Request::Detect
            | Request::Instruments
            | Request::EnableLoader
            | Request::GetTools
            | Request::Ambient { .. }
            | Request::PowerTest { .. }
            | Request::SetupCheck { .. } => 0,
            Request::Lut { idx, .. } => *idx,
            Request::Hdr { unit, .. }
            | Request::TvPatches { unit, .. }
            | Request::TvSpot { unit, .. } => unit.idx,
            Request::Setup { unit, .. }
            | Request::Fix { unit, .. }
            | Request::Read(unit)
            | Request::Spot(unit)
            | Request::Quick(unit, _)
            | Request::Before(unit, _)
            | Request::Black { unit, .. }
            | Request::Brightness { unit, .. }
            | Request::White { unit, .. }
            | Request::Calibrate { unit, .. }
            | Request::Verify { unit, .. }
            | Request::Undo { unit, .. }
            | Request::Redo { unit, .. }
            | Request::Preview { unit, .. }
            | Request::Point { unit, .. }
            | Request::Fingerprint { unit, .. }
            | Request::Meter(unit) => unit.idx,
        }
    }

    /// Read at the meter's place (found during line-up) instead of the place the request was made with.
    pub fn set_place(&mut self, place: Place) {
        if let Some(u) = self.unit_mut() {
            u.ctx.place = place;
        }
    }

    fn unit_mut(&mut self) -> Option<&mut Unit> {
        match self {
            Request::Detect
            | Request::Instruments
            | Request::EnableLoader
            | Request::GetTools
            | Request::Ambient { .. }
            | Request::PowerTest { .. }
            | Request::SetupCheck { .. }
            | Request::Lut { .. } => None,
            Request::Hdr { unit, .. }
            | Request::TvPatches { unit, .. }
            | Request::TvSpot { unit, .. }
            | Request::Setup { unit, .. }
            | Request::Fix { unit, .. }
            | Request::Read(unit)
            | Request::Spot(unit)
            | Request::Quick(unit, _)
            | Request::Before(unit, _)
            | Request::Black { unit, .. }
            | Request::Brightness { unit, .. }
            | Request::White { unit, .. }
            | Request::Calibrate { unit, .. }
            | Request::Verify { unit, .. }
            | Request::Undo { unit, .. }
            | Request::Redo { unit, .. }
            | Request::Preview { unit, .. }
            | Request::Point { unit, .. }
            | Request::Fingerprint { unit, .. }
            | Request::Meter(unit) => Some(unit),
        }
    }

    fn run(self, cancel: &AtomicBool, emit: &Emit) -> Result<Outcome> {
        let before = matches!(self, Request::Before(..));
        match self {
            Request::Detect => Ok(Outcome::Detected(Box::new(detect()?))),
            Request::Instruments => Ok(Outcome::Instruments(instruments()?)),
            Request::Setup { unit, name } => Ok(Outcome::Setup(setup(&unit, &name)?)),
            Request::Read(u) => Ok(Outcome::Reading(read_white(&u, cancel)?)),
            Request::Spot(u) => Ok(Outcome::Reading(read_spot(
                u.instrument,
                &u.ccss,
                &u.observer,
                cancel,
            )?)),
            Request::Quick(u, pipe) | Request::Before(u, pipe) => {
                let (t, analysis) = if before {
                    read_before(&u, cancel, emit)?
                } else {
                    read_quick(&u, false, cancel, emit)?
                };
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
            Request::Undo {
                unit,
                scope,
                held_ms,
            } => {
                let report = undo_run(&unit, &scope, held_ms)?;
                report
                    .into_result()
                    .map(Outcome::Undone)
                    .map_err(|e| anyhow::anyhow!(e))
            }
            Request::Redo { unit, id, shown } => Ok(Outcome::Undone(redo_run(&unit, id, &shown)?)),
            Request::Preview { unit, id, side } => {
                Ok(Outcome::Undone(preview_run(&unit, id, side)?))
            }
            Request::EnableLoader => Ok(Outcome::Loader(enable_loader_elevated()?)),
            Request::GetTools => {
                let root = crate::paths::stick_root();
                crate::prepare::prepare_argyll(
                    &root,
                    &root.join("tools").join("downloads"),
                    Some(crate::paths::platform_dir()),
                    &mut |_| {},
                )?;
                Ok(Outcome::Tools)
            }
            Request::Point { unit, cfg, at } => {
                Ok(Outcome::Point(read_point(&unit, &cfg, at, cancel)?))
            }
            Request::Meter(u) => Ok(Outcome::Reading(read_white_now(&u, cancel)?)),
            Request::Ambient { instrument, cfg } => {
                Ok(Outcome::Ambient(ambient::read(instrument, &cfg, cancel)?))
            }
            Request::SetupCheck { screens } => {
                let cfg = setup_check::config()?;
                // Each screen is found again by its key inside `check`, so a refresh rate that was just changed shows
                // as it is now and a renumbered display never lends its values to another screen.
                Ok(Outcome::Checked(Box::new(setup_check::check(
                    &cfg, &screens,
                ))))
            }
            Request::Fingerprint { unit, hints, store } => Ok(Outcome::Fingerprint(Box::new(
                fingerprint_run(&unit, &hints, store, cancel, emit)?,
            ))),
            Request::PowerTest { screens, phase } => Ok(Outcome::PowerTest(Box::new(
                crate::power_test::run(&screens, phase)?,
            ))),
            Request::Fix { unit, fix } => Ok(Outcome::Fixed(apply_fix(&unit, &fix)?)),
            Request::Lut {
                spec,
                profile,
                cal,
                work,
                out,
                stem,
                ..
            } => {
                let cfg = crate::lut::config()?;
                Ok(Outcome::Lut(Box::new(crate::lut::export(
                    &cfg,
                    &spec,
                    &profile,
                    cal.as_deref(),
                    &work,
                    &out,
                    &stem,
                    |_| {},
                )?)))
            }
            Request::Hdr { unit, plan } => Ok(Outcome::Hdr(Box::new(crate::hdr::measure(
                &unit, &plan, cancel, emit,
            )?))),
            Request::TvPatches { unit, rgbs, scale } => {
                Ok(Outcome::Tv(read_tv(&unit, &rgbs, scale, cancel)?))
            }
            Request::TvSpot { unit, slot } => Ok(Outcome::Tv(read_tv_spot(&unit, &slot)?)),
        }
    }
}

/// `store` keeps the result as the reference; otherwise it is compared with the kept one (or becomes it when none).
fn fingerprint_run(
    u: &Unit,
    hints: &crate::fingerprint::Hints,
    store: bool,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<crate::fingerprint::Done> {
    let cfg = crate::fingerprint::config()?;
    let fp = crate::fingerprint::measure(u, &cfg, hints, cancel, emit)?;
    let key = Naming::load().screen_key(&u.display);
    let mut kept = crate::persist::Store::load();
    let learned = kept.screens.entry(key.clone()).or_default();
    let lost = match (&learned.fingerprint, store) {
        (Some(old), false) => {
            let texts = data::Texts::load().unwrap_or_else(|_| data::Texts::empty());
            Some(crate::fingerprint::diff(&cfg, old, &fp, hints, &texts))
        }
        _ => None,
    };
    if lost.is_none() || store {
        learned.fingerprint = Some(fp.clone());
        kept.save()?;
    }
    Ok(crate::fingerprint::Done {
        key,
        name: u.ctx.name.clone(),
        fingerprint: fp,
        lost,
    })
}

/// Run a request on its own thread; the result (also a panic) arrives as an [`Event::Done`].
pub fn spawn(mut req: Request, cancel: Arc<AtomicBool>, emit: Emit) {
    let (job, idx) = (req.job(), req.idx());
    // Every job that changes something shows its Changes card in the window and waits for the answer.
    if let Some(u) = req.unit_mut() {
        u.ctx.gate = Gate::Window(emit.clone(), cancel.clone());
    }
    std::thread::spawn(move || {
        let e2 = emit.clone();
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| req.run(&cancel, &e2)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the program hit an unexpected problem")))
                .map_err(|e| format!("{e:#}"));
        emit(Event::Done { job, idx, result });
    });
}

// A screen that is not connected.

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
pub fn read_spot(
    instrument: u32,
    ccss: &Option<PathBuf>,
    observer: &Option<String>,
    cancel: &AtomicBool,
) -> Result<Reading> {
    let mut a = vec![format!("-c{instrument}"), "-e".to_string()];
    if let Some(c) = ccss {
        a.extend(["-X".to_string(), c.display().to_string()]);
        if let Some(o) = observer {
            a.extend(["-Q".to_string(), o.clone()]);
        }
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
