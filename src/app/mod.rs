//! The window: the shell every screen shares (step strip, progress, content column, action bar), the session state, and
//! the worker events. The screens themselves are in `screens.rs`; the order they come in is `data/flow.toml`.

mod changes_ui;
mod check;
mod comfort;
mod extras;
mod extras_screen;
mod install_ui;
pub mod measuring;
mod output;
mod palette_ui;
mod screens;
mod shot;
mod stick;
pub mod theme;
mod tvmode;

use crate::{
    analyse::Analysis,
    data::{self, KnownModel, MonitorFile, PanelType, Pipeline, ReferenceKind, Target, Texts},
    display::Display,
    finetune::{self, Nudge},
    flow::{Flow, FlowContext, Pos},
    history,
    jobs::{
        self, DdcInfo, Detected, Emit, Event, GainRules, Goal, Job, Outcome, Reading, Request, Unit,
    },
    matching,
    naming::{self, DisplayDirs, Naming, UserNames},
    observer::{self, CorrectionKind, Observers},
    paths,
    progress::Progress,
    references::{self, Reference as SavedReference},
    report::{Assessment, Change, DisplayResult},
    results::{self, RunDir},
    sys, uniformity, validate,
};
use anyhow::Result;
use comfort::Comfort;
use eframe::egui::{
    self, Align, Layout, Margin, RichText, Vec2, ViewportBuilder, ViewportId, pos2, vec2,
};
use output::Output;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
use stick::Stick;
use theme::{Semibold, primary_button, secondary_button, text_button};
use tvmode::Tv;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dimming {
    Idle,
    Running,
    Passed,
    Failed,
    Skipped,
}

/// Why a quick reading was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QuickFor {
    Hang,
    Reference,
    Check,
    Limits,
    /// "Check this screen" on the Extras screen.
    Screen,
}

pub struct DState {
    pub d: Display,
    /// The friendly name people see (a name they gave it, else the library's, else the system's), unique among the
    /// screens connected now.
    pub friendly: String,
    /// `Displays/<friendly>/{Profiles,Backups,Reports,Work}` on the stick.
    pub dirs: Option<DisplayDirs>,
    pub monitor: Option<usize>,
    pub argyll_no: Option<u32>,
    pub ticked: bool,
    /// The panel technology the person chose for a screen with no data file.
    pub tech: Option<String>,
    pub ddc: Option<DdcInfo>,
    pub setup_error: bool,
    pub run_dir: Option<PathBuf>,
    pub setup_done: bool,
    pub dimming: Dimming,
    pub black: [Option<f64>; 2],
    pub live: Option<Reading>,
    pub trail: Vec<[f64; 2]>,
    pub before: Option<Analysis>,
    pub brightness_reached: Option<bool>,
    pub white_reached: Option<bool>,
    pub white_skipped: bool,
    pub changes: Vec<Change>,
    pub notes: Vec<String>,
    pub profile: Option<PathBuf>,
    pub cal: Option<PathBuf>,
    pub after: Option<Analysis>,
    pub installed: bool,
    pub loader_off: bool,
    pub error: Option<String>,
    pub finished: bool,
    pub matched_to: Option<String>,
    pub rounds: u32,
    pub undone: Vec<String>,
    /// PASS or FAIL of the finished screen, and the line comparing it with the last check.
    pub validation: Option<validate::Validation>,
    pub drift: Option<String>,
    /// The white found by eye (xy), used as the goal instead of the preset's.
    pub fine_xy: Option<[f64; 2]>,
    pub wants_fine_tune: bool,
    pub wants_evenness: bool,
    pub even: EvenRun,
    pub meter: Option<validate::SelfCheck>,
    pub meter_skipped: bool,
    /// Whites found by eye and kept for this screen, and its history, read when its folders are made.
    pub stored: Vec<finetune::Stored>,
    pub history: Vec<history::Entry>,
    /// What the monitor's save did after the last loop that changed its settings ("make it stick").
    pub kept: Option<crate::changes::Kept>,
}

/// The evenness check of one screen: the grid, the points read so far and the result.
#[derive(Default)]
pub struct EvenRun {
    /// Key of the grid in `data/uniformity.toml` ("3x3", "5x5").
    pub grid: String,
    pub readings: Vec<uniformity::Reading>,
    pub summary: Option<uniformity::Summary>,
}

/// Where the by-eye fine-tune is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FinePhase {
    /// The person is looking and nudging.
    Nudging,
    /// The white is being moved with the monitor's gains.
    Applying,
    /// The white is being measured again.
    Measuring,
    Done,
}

pub struct FineState {
    pub idx: usize,
    pub nudge: Nudge,
    pub extended: bool,
    /// What each viewer settled on.
    pub viewers: Vec<Nudge>,
    pub phase: FinePhase,
    /// The goal white before the nudge.
    pub base_xy: [f64; 2],
    /// A line saying how it ended (a text key).
    pub result: Option<&'static str>,
}

impl DState {
    fn new(d: Display) -> DState {
        DState {
            friendly: d.name.clone(),
            dirs: None,
            d,
            monitor: None,
            argyll_no: None,
            ticked: false,
            tech: None,
            ddc: None,
            setup_error: false,
            run_dir: None,
            setup_done: false,
            dimming: Dimming::Idle,
            black: [None; 2],
            live: None,
            trail: vec![],
            before: None,
            brightness_reached: None,
            white_reached: None,
            white_skipped: false,
            changes: vec![],
            notes: vec![],
            profile: None,
            cal: None,
            after: None,
            installed: false,
            loader_off: false,
            error: None,
            finished: false,
            matched_to: None,
            rounds: 0,
            undone: vec![],
            validation: None,
            drift: None,
            fine_xy: None,
            wants_fine_tune: false,
            wants_evenness: false,
            even: EvenRun::default(),
            meter: None,
            meter_skipped: false,
            stored: vec![],
            history: vec![],
            kept: None,
        }
    }
}

/// The trusted screen of the "match" and "best" goals.
#[derive(Default)]
pub struct Reference {
    /// A saved reference (on the stick or shipped with the kit), by its place in `App::refs`.
    pub saved: Option<usize>,
    /// A connected screen, or None for another device's screen (an iPad).
    pub idx: Option<usize>,
    pub unconnected: bool,
    pub kind: Option<usize>,
    pub reading: Option<Reading>,
    pub analysis: Option<Analysis>,
}

#[derive(Default)]
pub struct Room {
    pub warmup_started: Option<Instant>,
    pub warmup_skipped: bool,
    pub dimmed: bool,
    pub night_off: bool,
    pub true_tone_off: bool,
    pub night_shift_off: bool,
    pub auto_brightness_off: bool,
}

pub struct Overlay {
    pub idx: usize,
    pub kind: OverlayKind,
    pub until: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    Number,
    /// A plain dark screen with a thin circle where the colorimeter goes.
    Circle,
    /// A white surround, for the black-on-white test of automatic dimming.
    White,
    /// A thin ring where the next point of the evenness grid is (thousandths across and down).
    Spot(u16, u16),
    /// The two patches of the by-eye fine-tune: white and grey, each as the colour to draw.
    Patches([u8; 3], [u8; 3]),
    /// The picture of the before and after toggle.
    Scene,
    /// One-pixel stripes of two colours, for the television's full-chroma (4:4:4) check.
    Chroma,
    /// The signal check's 16 grey steps, full screen, for a screen whose output goes into a capture device.
    Wedge,
    /// The measured screen during a run: its surround and, during line-up, the box.
    Surround,
    /// A further screen during a run: plain black.
    Black,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Next,
    /// The trusted screen is not calibrated yet: calibrate it alone first.
    CalibrateRefFirst,
    /// The trusted screen is calibrated: go on to matching the others to it.
    MatchOthers,
    Back,
    ModeContinue,
    RunInstall,
    OpenInstalled,
    MeasurePalette,
    Quit,
    Stop,
    OpenReport,
    InPlace,
    CheckDimming,
    CarryOnDimming,
    RetrySetup,
    RefMeasure,
    QuickCheck,
    UseBest,
    UseDifferent,
    Remeasure,
    FinishScreen,
    /// Read the next point of the evenness grid.
    EvenMeasure,
    /// Ask for the fine-tune or the evenness check from the "done" screen.
    WantFineTune,
    WantEvenness,
    /// Read white for the colorimeter self-check, or leave the check out.
    MeterRead,
    MeterSkip,
    /// The person is happy with the patches as they are (one viewer's choice).
    FineSame,
    /// Use the viewers' choice.
    FineApply,
    /// Leave the fine-tune without changing anything.
    FineSkip,
    /// Open the Extras screen from the welcome screen.
    OpenExtras,
}

#[derive(Default)]
pub struct Bar {
    pub back: Option<&'static str>,
    pub secondary: Option<(String, Act)>,
    pub primary: Option<(String, Act, bool)>,
    pub hint: Option<String>,
}

pub struct RecoverItem {
    /// The screen's change log and the rows a visit left unfinished.
    pub pending: crate::undo::Pending,
    /// Exactly what a put-back would change, as the undo sheet lists it.
    pub sheet: crate::undo::UndoSheet,
    pub name: String,
    pub result: Option<Result<Vec<String>, String>>,
}

pub struct App {
    pub texts: Texts,
    pub flow: Flow,
    pub pipe: Pipeline,
    pub targets: Vec<(String, Target)>,
    pub monitors: Vec<MonitorFile>,
    pub panels: BTreeMap<String, PanelType>,
    pub kinds: Vec<ReferenceKind>,
    pub known: Vec<KnownModel>,
    /// The observer readings are worked out with, and the ones on offer.
    pub observers: Observers,
    pub observer_id: String,
    /// Saved references: the kit's and the person's own.
    pub refs: Vec<SavedReference>,
    pub val_limits: Option<validate::Limits>,
    pub uni_cfg: Option<uniformity::Config>,
    pub fine_rules: Option<finetune::Rules>,
    pub match_cfg: Option<matching::Config>,
    pub rem_rules: Option<history::ReminderRules>,
    /// Screens due a check, worked out from the history on the stick when the kit opened.
    pub reminders: Vec<history::Reminder>,
    /// The fine-tune in progress.
    pub fine: Option<FineState>,
    /// The comfort extras: room light, batch mode, set-up check, day and night, before and after, Apple Fine-Tune.
    pub comfort: Comfort,
    /// How monitors keep their settings: what changed since last time, the power test, the sign-in choice.
    pub stick: Stick,
    /// The start-up check of the screens has been asked for (once per start of the program).
    startup_checked: bool,
    /// `gui --measure-settings N`: measure that screen once the screens are found, print, and quit.
    measure_run: Option<usize>,
    /// The HDR and 3D LUT extras.
    pub output: Output,
    /// Television mode.
    pub tv: Tv,
    /// Every extra, from `data/extras.toml`: the Extras screen and the card on a finished screen are drawn from it.
    pub extras: Vec<extras_screen::ExtraDef>,
    /// Startup portable/install choice and per-user installation state (`install_ui.rs`).
    pub install: install_ui::InstallState,
    /// Physical colour palette (ColorChecker Classic 24) verification and viewing light (`palette_ui.rs`).
    pub palette: palette_ui::PaletteState,
    /// The signal check (a USB capture device reads a grey wedge).
    pub signal: extras_screen::SignalState,
    pub signal_open: bool,
    pub load_error: Option<String>,
    /// Data problems that do not stop the program: a monitor file that could not be read, a correction file that is
    /// not on the stick. Shown on the welcome screen.
    pub data_warnings: Vec<String>,
    /// Monitors whose data file names a correction file that is not on the stick (found when screens are detected).
    pub ccss_warnings: Vec<String>,
    /// False when `pipeline.toml` could not be read; then nothing measures.
    pipe_ok: bool,
    /// The window was asked to close while a job runs: it closes when the job has stopped and tidied up.
    closing: bool,

    pub pos: Pos,
    pub displays: Vec<DState>,
    pub instruments: Vec<(u32, String)>,
    pub instrument_poll: Option<Instant>,
    pub instrument_since: Instant,
    pub argyll_error: Option<String>,
    /// Why "Get the measuring tools" failed (offline, a checksum that did not match).
    pub tools_error: Option<String>,
    pub detected: bool,

    pub goal: Option<String>,
    pub target_key: String,
    pub keep_brightness: bool,
    pub gamma_pick: Option<f64>,
    pub reference: Reference,
    pub best: Vec<(usize, f64, crate::matching::Why)>,
    pub best_choosing: bool,
    pub room: Room,

    pub busy: Option<Job>,
    pub busy_idx: usize,
    pub progress: Option<Progress>,
    pub cancel: Arc<AtomicBool>,
    pub quick_for: QuickFor,
    pub last_read: Option<Instant>,
    pub auto_read: bool,
    pub overlays: Vec<Overlay>,
    /// The measuring run's screens while one is open (`measuring.rs`).
    pub stage: Option<measuring::Stage>,
    /// The dimming readings' white surround, drawn by the system (`measuring.rs`).
    pub white_cover: Option<(usize, crate::cover_window::Cover)>,
    pub confirm_stop: bool,
    pub note: Option<String>,
    pub recover: Option<Vec<RecoverItem>>,
    pub loader_admin_needed: bool,
    pub hdr_turned_off: Vec<usize>,
    /// Black covers on the screens that are neither worked on nor hold the window, while a step reads the meter.
    pub dark_covers: Vec<crate::cover_window::Cover>,
    /// The trusted screen is being calibrated first; when it is done the others are matched to it. Its number and
    /// the ticks to put back.
    pub match_after: Option<(usize, Vec<bool>)>,
    /// When the running job started and the readings it has reported, for the line that says how far it is.
    pub busy_since: Option<Instant>,
    pub busy_reads: u32,
    /// Screens whose brightness step already ran a second time after the white moved it (once per screen).
    pub rebrightened: Vec<usize>,

    pub session_dir: PathBuf,
    /// This visit's id in the change logs.
    pub session_id: String,
    /// Names people gave their screens, kept on the stick.
    pub user_names: UserNames,
    pub naming: Naming,
    pub report_path: Option<PathBuf>,
    pub undo_open: bool,
    /// The Changes card, the undo sheet and "Something looks wrong?" (`changes_ui.rs`).
    pub card_view: Option<changes_ui::CardView>,
    pub sheet: Option<changes_ui::SheetView>,
    pub wrong: Option<changes_ui::WrongView>,
    pub more_open: bool,
    pub check: check::CheckState,
    pub where_open: bool,
    pub observer_open: bool,

    tx: Sender<Event>,
    rx: Receiver<Event>,
    ctx: egui::Context,
    _awake: sys::Awake,
    frames: u32,
    shot: Option<(PathBuf, u32)>,
    /// A screenshot run only: how far to scroll the screen (`MC_SHOT_SCROLL`, in points).
    shot_scroll: Option<f32>,
    shot_done: Arc<AtomicBool>,
    dark_override: bool,
}

pub struct Options {
    /// Measure this screen's menu-only settings (1 is the first in `detect`), print the result and quit.
    pub measure_settings: Option<usize>,
    /// Jump to this step and save a PNG of the window to the path, then quit (checks a screen without clicking).
    pub shot: Option<(String, PathBuf)>,
    pub size: Option<[f32; 2]>,
    /// Draw at this zoom, as a screen scaled to 150 % would (screenshot checks of the scaled look).
    pub scale: Option<f32>,
    /// "light" or "dark" in place of the system's theme.
    pub theme: Option<String>,
}

/// Open the window.
pub fn run(opts: Options) -> Result<()> {
    let zoom = opts.scale.unwrap_or(1.0).clamp(0.5, 4.0);
    let size = opts.size.unwrap_or([1000.0, 720.0]);
    let size = [size[0] * zoom, size[1] * zoom];
    let native = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([360.0, 480.0])
            .with_title("Monitor Calibrator"),
        ..Default::default()
    };
    eframe::run_native(
        "Monitor Calibrator",
        native,
        Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, opts)))),
    )
    .map_err(|e| anyhow::anyhow!("cannot open the window: {e}"))
}

impl App {
    fn new(ctx: &egui::Context, opts: Options) -> App {
        let (tx, rx) = channel();
        let mut load_error = None;
        let texts = match Texts::load() {
            Ok(t) => t,
            Err(e) => {
                load_error = Some(format!("{e:#}"));
                Texts::empty()
            }
        };
        let mut keep = |r: Result<()>| {
            if let Err(e) = r {
                load_error.get_or_insert(format!("{e:#}"));
            }
        };
        let flow = data::flow_steps().map(Flow::new);
        let pipe = Pipeline::load();
        let targets = data::targets();
        let kinds = data::reference_kinds();
        let monitors = data::monitors();
        let panels = data::panel_types();
        let known = data::known_models();
        // A file that cannot be read stops the Start button and is named on screen; the shared data files all count.
        fn problem<T>(r: &Result<T>) -> Result<()> {
            r.as_ref().map(|_| ()).map_err(|e| anyhow::anyhow!("{e:#}"))
        }
        keep(problem(&flow));
        keep(problem(&pipe));
        keep(problem(&targets));
        keep(problem(&kinds));
        keep(problem(&panels));
        keep(problem(&known));
        keep(problem(&monitors));
        // One bad monitor file only loses that monitor: the others stay, and the bad one is named.
        let (monitors, mut data_warnings) = monitors.unwrap_or_default();
        // The extras' own data: a file that cannot be read turns that extra off and is named on the welcome screen.
        let observers = observer::load().unwrap_or_else(|e| {
            data_warnings.push(format!("{e:#}"));
            observer::load_or_default()
        });
        let val_limits = validate::limits()
            .inspect_err(|e| data_warnings.push(format!("{e:#}")))
            .ok();
        let uni_cfg = uniformity::config()
            .inspect_err(|e| data_warnings.push(format!("{e:#}")))
            .ok();
        let fine_rules = finetune::rules()
            .inspect_err(|e| data_warnings.push(format!("{e:#}")))
            .ok();
        let match_cfg = matching::config()
            .inspect_err(|e| data_warnings.push(format!("{e:#}")))
            .ok();
        let pipe_ok = pipe.is_ok();
        if crate::paths::translocated() {
            load_error.get_or_insert_with(|| crate::paths::TRANSLOCATED_STEPS.to_string());
        }
        let mut targets: Vec<(String, Target)> = targets
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| k != "match")
            .collect();
        targets.sort_by(|a, b| {
            a.1.nits
                .partial_cmp(&b.1.nits)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.title.cmp(&b.1.title))
        });
        // One visit = one start of the program. Its changes are one session in each screen's change log; its own files
        // (the visit report, working files of a screen that is not calibrated) go in `Displays/Visits/<date time>`.
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M").to_string();
        let session_dir = paths::displays_dir().join("Visits").join(&stamp);
        let session_id = format!("visit {stamp}");
        let pending = crate::undo::pending();
        let recover = (!pending.is_empty()).then(|| {
            pending
                .into_iter()
                .map(|p| RecoverItem {
                    name: p.device_name.clone(),
                    sheet: crate::undo::UndoSheet::build(
                        &crate::changes::ChangeLog::open(&p.log_path),
                        &crate::undo::Scope::Rows(p.ids.clone()),
                        &texts,
                    ),
                    pending: p,
                    result: None,
                })
                .collect()
        });
        let shot = opts.shot.as_ref().map(|(_, p)| (p.clone(), 0));
        let comfort = Comfort::load(&mut data_warnings);
        let output = Output::load(&mut data_warnings);
        let stick = Stick::load(&mut data_warnings);
        let tv = Tv::load(&mut data_warnings);
        let extras = extras_screen::load().unwrap_or_else(|e| {
            data_warnings.push(format!("{e:#}"));
            vec![]
        });
        let mut app = App {
            comfort,
            stick,
            startup_checked: false,
            measure_run: opts.measure_settings,
            output,
            tv,
            extras,
            install: install_ui::InstallState::default(),
            palette: palette_ui::PaletteState::default(),
            signal: extras_screen::SignalState::default(),
            signal_open: false,
            texts,
            flow: flow.unwrap_or_else(|_| Flow::new(vec![])),
            // Only a placeholder to build the window with: nothing measures or changes a screen without the real
            // file (`spawn` refuses, and the Start button is off).
            pipe: pipe.unwrap_or_else(|_| placeholder_pipeline()),
            pipe_ok,
            targets,
            monitors,
            panels: panels.unwrap_or_default(),
            kinds: kinds.unwrap_or_default(),
            known: known.unwrap_or_default(),
            observer_id: observers.default.clone(),
            observers,
            refs: references::load_all(),
            val_limits,
            uni_cfg,
            fine_rules,
            match_cfg,
            rem_rules: history::reminder_rules().ok(),
            reminders: history::all_due(chrono::Local::now().date_naive()),
            fine: None,
            load_error,
            data_warnings,
            ccss_warnings: vec![],
            closing: false,
            pos: Pos::new(
                if shot.is_none()
                    && opts.measure_settings.is_none()
                    && paths::run_mode() == paths::RunMode::Portable
                    && !paths::translocated()
                {
                    "mode_choice"
                } else {
                    "welcome"
                },
                None,
            ),
            displays: vec![],
            instruments: vec![],
            instrument_poll: None,
            instrument_since: Instant::now(),
            argyll_error: None,
            tools_error: None,
            detected: false,
            goal: None,
            target_key: "standard".into(),
            keep_brightness: false,
            gamma_pick: None,
            reference: Reference::default(),
            best: vec![],
            best_choosing: false,
            room: Room::default(),
            busy: None,
            busy_idx: 0,
            progress: None,
            cancel: Arc::new(AtomicBool::new(false)),
            quick_for: QuickFor::Hang,
            last_read: None,
            auto_read: true,
            overlays: vec![],
            stage: None,
            white_cover: None,
            confirm_stop: false,
            note: None,
            recover,
            loader_admin_needed: false,
            hdr_turned_off: vec![],
            dark_covers: Vec::new(),
            match_after: None,
            busy_since: None,
            busy_reads: 0,
            rebrightened: Vec::new(),
            session_dir,
            session_id,
            user_names: UserNames::load(),
            naming: Naming::load(),
            report_path: None,
            undo_open: false,
            card_view: None,
            sheet: None,
            wrong: None,
            more_open: false,
            check: check::CheckState::default(),
            where_open: false,
            observer_open: false,
            tx,
            rx,
            ctx: ctx.clone(),
            _awake: sys::Awake::new(),
            frames: 0,
            shot_scroll: shot
                .as_ref()
                .and_then(|_| std::env::var("MC_SHOT_SCROLL").ok()?.parse().ok()),
            shot,
            shot_done: Arc::new(AtomicBool::new(false)),
            dark_override: false,
        };
        theme::apply(ctx);
        if let Some(z) = opts.scale {
            ctx.set_zoom_factor(z.clamp(0.5, 4.0));
        }
        match opts.theme.as_deref() {
            Some("light") => ctx.set_theme(egui::ThemePreference::Light),
            Some("dark") => ctx.set_theme(egui::ThemePreference::Dark),
            _ => {}
        }
        // A run that ended in a crash may have left the pointer kept to one screen.
        if app.shot.is_none() {
            crate::stage_os::release_pointer();
        }
        app.spawn(Request::Detect);
        if let Some((step, _)) = opts.shot {
            let per = app
                .flow
                .steps()
                .iter()
                .any(|s| s.id == step && s.per_display);
            app.pos = Pos::new(&step, per.then_some(0));
            if step == "check_screen" {
                app.pos = Pos::new("extras", None);
                app.check.open = true;
            }
            if step == "palette" {
                app.palette_shot_fill();
            }
            // The card, the sheet and the list of changes are windows over a screen, filled with made-up rows.
            if app.changes_shot_fill(&step) {
                app.pos = Pos::new("welcome", None);
            }
            // The power test and the set-up check with lost settings are panels of the Extras screen, filled with
            // made-up readings (a shot run starts no job that reaches a device).
            if let Some(screen) = app.stick_shot_fill(&step) {
                app.pos = Pos::new(screen, None);
            }
            // The goal the step belongs to, so the step count in the picture is that path's.
            let goal = if step.starts_with("tv_") {
                "tv"
            } else if step.starts_with("ref_") {
                "match"
            } else if matches!(step.as_str(), "quick_check" | "best_pick") {
                "best"
            } else {
                "accurate"
            };
            app.goal = Some(goal.into());
            app.signal_shot_fill();
        }
        app
    }

    pub fn t(&self, key: &str) -> String {
        self.texts.get(key)
    }

    pub fn tf(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.fmt(key, vars)
    }

    fn emit(&self) -> Emit {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        Arc::new(move |e| {
            let _ = tx.send(e);
            ctx.request_repaint();
        })
    }

    /// Start one job. Only one runs at a time: there is one colorimeter.
    pub fn spawn(&mut self, req: Request) {
        let job = req.job();
        // A screenshot run only looks: it starts nothing that reaches a colorimeter, a monitor, a profile, a capture
        // device or the Windows loader. Only looking for the screens and the colorimeter may run.
        if self.shot.is_some() && !matches!(job, Job::Detect | Job::Instruments) {
            return;
        }
        // Without the real pipeline settings (refinement rounds and the like) nothing measures or changes a screen.
        if !self.pipe_ok
            && !matches!(
                job,
                Job::Detect
                    | Job::Instruments
                    | Job::Undo
                    | Job::EnableLoader
                    | Job::GetTools
                    | Job::Ambient
                    | Job::SetupCheck
                    | Job::PowerTest
                    | Job::Fingerprint
                    | Job::Fix
                    | Job::Lut
            )
        {
            self.note = Some(self.t("pipeline_unreadable"));
            return;
        }
        let polls = matches!(job, Job::Instruments);
        if !polls {
            self.busy = Some(job);
            self.busy_idx = req.idx();
            self.busy_since = Some(Instant::now());
            self.busy_reads = 0;
            self.progress = None;
            self.cancel = Arc::new(AtomicBool::new(false));
            // Nothing of ours may sit over the colorimeter's patch; only the white surround of the dimming test and
            // the measuring run's covers stay.
            self.overlays.retain(|o| {
                matches!(
                    o.kind,
                    OverlayKind::White | OverlayKind::Surround | OverlayKind::Black
                )
            });
        }
        jobs::spawn(req, self.cancel.clone(), self.emit());
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    // Units and goals.

    pub fn monitor_of(&self, idx: usize) -> Option<&MonitorFile> {
        self.displays
            .get(idx)
            .and_then(|d| d.monitor)
            .and_then(|m| self.monitors.get(m))
    }

    pub fn tech_of(&self, idx: usize) -> Option<String> {
        let d = self.displays.get(idx)?;
        self.monitor_of(idx)
            .map(|m| m.panel_tech.clone())
            .or_else(|| d.tech.clone())
    }

    pub fn ccss_of(&self, idx: usize) -> Option<PathBuf> {
        match self.monitor_of(idx) {
            Some(m) => data::ccss_for(Some(m), &self.panels),
            None => self
                .displays
                .get(idx)
                .and_then(|d| d.tech.as_deref())
                .and_then(|t| data::ccss_for_tech(t, &self.panels)),
        }
    }

    /// The friendly name of a screen.
    pub fn name_of(&self, idx: usize) -> String {
        self.displays
            .get(idx)
            .map(|d| d.friendly.clone())
            .unwrap_or_default()
    }

    /// The `-Q` value for readings through this correction file, or None for the colorimeter's own observer. An
    /// observer that cannot be used with the correction (it needs a spectral one) falls back to the standard.
    pub fn observer_flag(&self, ccss: Option<&std::path::Path>) -> Option<String> {
        self.observers
            .argyll_flag(&self.observer_id, CorrectionKind::of(ccss))
            .ok()
            .flatten()
    }

    /// The correction file's name for this screen, as the references and stored targets key it ("" for none).
    pub fn correction_name(&self, idx: usize) -> String {
        self.ccss_of(idx)
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default()
    }

    pub fn unit(&self, idx: usize) -> Unit {
        let d = &self.displays[idx];
        Unit {
            idx,
            display: d.d.clone(),
            // 0 is no Argyll display: a screen that could not be matched is never ticked, so this is not reached.
            argyll_no: d.argyll_no.unwrap_or(0),
            instrument: self.instruments.first().map_or(1, |i| i.0),
            ccss: self.ccss_of(idx),
            observer: self.observer_flag(self.ccss_of(idx).as_deref()),
            // Never empty: a screen with no folder of its own (a trusted screen that is not calibrated) works in the
            // session folder, not in whatever folder the program was started from.
            run_dir: d
                .run_dir
                .clone()
                .unwrap_or_else(|| self.session_dir.join(format!("screen-{}", idx + 1))),
            allowed: data::write_codes_for(
                self.monitor_of(idx),
                d.ddc
                    .as_ref()
                    .and_then(|i| i.caps.as_ref())
                    .map(|c| c.raw.as_str()),
            ),
            caps: d.ddc.as_ref().and_then(|i| i.caps.clone()),
            save: self.persist_for(idx).ddc_save,
            gains: GainRules {
                nominal: self.monitor_of(idx).and_then(|m| m.gain_nominal),
                need_preset: self.monitor_of(idx).and_then(|m| m.gains_need_preset),
            },
            ctx: jobs::Ctx {
                name: d.friendly.clone(),
                key: d.d.monitor_id(),
                dirs: d.dirs.clone(),
                session: self.session_id.clone(),
                target: self.target().map(|t| t.title.clone()).unwrap_or_default(),
                gate: jobs::Gate::default(),
                tone_note: self.tone_note(idx),
                place: self.place_of(idx),
            },
        }
    }

    /// Make the folders of every ticked screen that has none yet (`Displays/<Name>/...` and this run's working
    /// folder), before anything measures or changes it. A folder that cannot be made is shown, and that screen's jobs
    /// are not started.
    fn ensure_run_dirs(&mut self) {
        for i in 0..self.displays.len() {
            let dirs = DisplayDirs::new(&self.naming, &self.displays[i].friendly);
            let d = &mut self.displays[i];
            if !d.ticked || d.run_dir.is_some() {
                continue;
            }
            let made = dirs.create().and_then(|()| RunDir::create(&dirs.work()));
            d.stored = finetune::load(&dirs);
            d.history = history::load(&dirs);
            d.dirs = Some(dirs);
            match made {
                Ok(r) => d.run_dir = Some(r.path),
                Err(e) => {
                    let why = format!("{e:#}");
                    d.error = Some(why.clone());
                    d.setup_error = true;
                    self.note = Some(why);
                }
            }
        }
    }

    pub fn target(&self) -> Option<&Target> {
        self.targets
            .iter()
            .find(|(k, _)| *k == self.target_key)
            .map(|(_, t)| t)
    }

    /// The goal of the calibration for one screen: the chosen preset, or the trusted screen's measured white and tone.
    pub fn goal_for(&self, idx: usize) -> Goal {
        let mut g = self.goal_base();
        if let Some(xy) = self.fine_white(idx) {
            g.white_xy = xy;
        }
        // The tone curve is decided per screen (`[[tone]]` in data/ambient.toml): a MacBook Air is always 2.2, and a
        // MacBook Pro's 2.4 goes through its preset or Fine-Tune, so its profile keeps 2.2.
        if let Some(r) = self.tone_rule(idx, &g) {
            g.curve = crate::argyll::Curve::Power(r.power);
        }
        g
    }

    fn tone_rule(&self, idx: usize, g: &Goal) -> Option<&crate::ambient::ToneRule> {
        let d = &self.displays.get(idx)?.d;
        let bt = matches!(g.curve, crate::argyll::Curve::Bt1886(_));
        self.comfort
            .ambient
            .as_ref()?
            .tone_for(&d.computer, bt, g.gamma())
    }

    /// The sentence that says why this screen's curve is not the one asked for, when a tone rule changed it.
    pub fn tone_note(&self, idx: usize) -> Option<String> {
        let r = self.tone_rule(idx, &self.goal_base_with_white(idx))?;
        Some(self.t(&r.note_key))
    }

    fn goal_base_with_white(&self, idx: usize) -> Goal {
        let mut g = self.goal_base();
        if let Some(xy) = self.fine_white(idx) {
            g.white_xy = xy;
        }
        g
    }

    /// The pair a stored by-eye white belongs to: the reference's name when matching, else the standard white.
    pub fn pair_key(&self) -> String {
        if self.goal.as_deref() == Some("accurate") {
            return String::new();
        }
        match (self.reference.saved, self.reference.idx) {
            (Some(i), _) => self.refs.get(i).map(|r| r.name.clone()).unwrap_or_default(),
            (None, Some(i)) if !self.reference.unconnected => self.name_of(i),
            _ => "other".into(),
        }
    }

    /// The white found by eye for this screen: this visit's, else the one kept for this observer, correction and pair.
    pub fn fine_white(&self, idx: usize) -> Option<[f64; 2]> {
        let d = self.displays.get(idx)?;
        d.fine_xy.or_else(|| {
            finetune::lookup(
                &d.stored,
                &self.observer_id,
                &self.correction_name(idx),
                &self.pair_key(),
            )
            .map(|s| s.white_xy)
        })
    }

    fn goal_base(&self) -> Goal {
        if self.goal.as_deref() != Some("accurate")
            && let Some(r) = self.reference.saved.and_then(|i| self.refs.get(i))
        {
            return Goal {
                white_xy: r.white_xy,
                curve: r.curve_kind(),
                nits: Some(r.nits),
            };
        }
        if self.goal.as_deref() != Some("accurate")
            && let Some(a) = &self.reference.analysis
        {
            let gamma = ((a.gamma_avg * 20.0).round() / 20.0).clamp(1.6, 3.0);
            return Goal {
                white_xy: a.white_xy,
                curve: crate::argyll::Curve::Power(gamma),
                nits: Some(a.white_nits),
            };
        }
        if self.goal.as_deref() != Some("accurate")
            && let Some(r) = &self.reference.reading
        {
            return Goal {
                white_xy: r.xy,
                curve: crate::argyll::Curve::Power(2.2),
                nits: Some(r.nits),
            };
        }
        let t = self.target();
        let mut g = t.map_or(
            Goal {
                white_xy: crate::solve::D65_XY,
                curve: crate::argyll::Curve::Power(2.2),
                nits: Some(self.pipe.default_nits),
            },
            |t| Goal::from_target(t, None),
        );
        if let Some(gm) = self.gamma_pick {
            g.curve = crate::argyll::Curve::Power(gm);
        }
        if self.keep_brightness {
            g.nits = None;
        }
        g
    }

    /// How far a measured white is from this screen's goal white, in u'v' (D65 on the standard path).
    pub fn goal_distance(&self, idx: usize, a: &Analysis) -> f64 {
        crate::solve::uv_distance(
            a.white_uv,
            crate::solve::uv_from_xy(self.goal_for(idx).white_xy),
        )
    }

    pub fn goal_nits(&self, idx: usize) -> Option<f64> {
        self.goal_for(idx).nits
    }

    /// What the report judges this screen against: the target's name and plain sentence, and the goal's numbers.
    pub fn aim(&self, idx: usize) -> crate::verdict::AimSpec {
        let (title, note) = if self.goal.as_deref() == Some("accurate") || self.goal.is_none() {
            self.target().map_or((String::new(), None), |t| {
                (t.title.clone(), Some(t.note.clone()))
            })
        } else {
            (self.t("target_matched"), None)
        };
        crate::verdict::AimSpec::from_goal(&title, note, &self.goal_for(idx))
    }

    pub fn target_words(&self, idx: usize) -> String {
        let g = self.goal_for(idx);
        let name = if self.goal.as_deref() == Some("accurate") {
            self.target().map_or_else(String::new, |t| t.title.clone())
        } else {
            self.t("target_matched")
        };
        let line = format!(
            "{name}: white {:.4},{:.4}, gamma {:.2}, {}",
            g.white_xy[0],
            g.white_xy[1],
            g.gamma(),
            g.nits
                .map_or("the screen's own brightness".to_string(), |n| format!(
                    "{n:.0} cd/m2"
                ))
        );
        match self.tone_note(idx) {
            Some(n) => format!("{line}. {n}"),
            None => line,
        }
    }

    // Moving between steps.

    pub fn go(&mut self, pos: Pos) {
        // The black covers of the step that is left go; the next step opens its own.
        self.dark_covers.clear();
        // The before and after toggle puts the calibration back as soon as its step is left.
        if pos.step != "compare" {
            self.comfort.end_preview();
        }
        if pos.step == "room" {
            self.read_mac_marks();
        }
        // The main path starts from the welcome screen: a television chosen on the Extras screen does not stay chosen.
        if pos.step == "welcome" && self.goal.as_deref() == Some("tv") {
            self.goal = None;
        }
        // A goal is already chosen when the goal screen opens: the person only has to change it.
        if pos.step == "goal" && self.goal.is_none() {
            self.goal = Some("accurate".into());
        }
        if pos.step != "extras" {
            self.overlays.retain(|o| o.kind != OverlayKind::Wedge);
        }
        if pos.step == "hdr" {
            self.refresh_hdr_state();
        }
        // The live meter's colorimeter session ends when the television steps are left.
        if !pos.step.starts_with("tv_") {
            self.tv.stop_spot();
        }
        self.pos = pos;
        self.note = None;
        self.confirm_stop = false;
        self.auto_read = true;
        self.overlays.retain(|o| o.until.is_some());
        // Before the first reading (the quick check of the "best" goal comes before the monitor set-up).
        self.ensure_run_dirs();
        self.on_enter();
        self.ctx.request_repaint();
    }

    fn on_enter(&mut self) {
        if self.pos.step == "best_pick" {
            self.rank_best();
            self.reference.idx = self.best.first().map(|b| b.0);
            self.best_choosing = false;
        }
        let Some(idx) = self.pos.display else {
            return;
        };
        if idx >= self.displays.len() {
            return;
        }
        // Before anything is drawn on the screen being worked on: the window moves to another screen, and while a
        // step reads the colorimeter the other screens go dark so their light does not reach it.
        self.window_off_measured(idx);
        if measuring::READING_STEPS.contains(&self.pos.step.as_str()) {
            self.darken_others(idx);
        }
        match self.pos.step.as_str() {
            "monitor_setup"
                if !self.displays[idx].setup_done
                    && self.displays[idx].run_dir.is_some()
                    && !self.is_busy() =>
            {
                self.displays[idx].setup_error = false;
                self.displays[idx].error = None;
                let name = self.name_of(idx);
                let unit = self.unit(idx);
                self.spawn(Request::Setup { unit, name });
            }
            "hang" => {
                self.overlay_circle(idx);
            }
            "fine_tune" => self.start_fine(idx),
            "brightness" | "white" => self.batch_enter(idx),
            // The picture goes on the screen being compared; nothing changes until a button is pressed. A screenshot
            // run opens no extra window.
            "compare" if self.shot.is_none() => self.compare_overlay(idx),
            "evenness" => {
                let d = &mut self.displays[idx];
                if d.even.summary.is_none() && d.even.readings.is_empty() {
                    d.even.grid = self
                        .uni_cfg
                        .as_ref()
                        .map(|c| c.default_grid.clone())
                        .unwrap_or_default();
                }
                self.even_spot(idx);
            }
            "dimming_check" if self.displays[idx].dimming == Dimming::Idle => {
                self.start_dimming(idx);
            }
            "measure"
                if self.displays[idx].profile.is_none()
                    && !self.is_busy()
                    && self.stage.is_none() =>
            {
                self.stage_begin(idx, self.calibrate_request(idx));
            }
            "verify" if self.displays[idx].after.is_none() && !self.is_busy() => {
                if let Some(req) = self.verify_request(idx) {
                    self.stage_begin(idx, req);
                }
            }
            _ => {}
        }
    }

    fn overlay_circle(&mut self, idx: usize) {
        // Not on a screen that carries the program's own window: the circle is for the screen being measured.
        if self.displays.len() > 1 {
            self.overlays.retain(|o| o.kind != OverlayKind::Circle);
            self.overlays.push(Overlay {
                idx,
                kind: OverlayKind::Circle,
                until: None,
            });
        }
    }

    fn start_dimming(&mut self, idx: usize) {
        self.displays[idx].dimming = Dimming::Running;
        self.displays[idx].black = [None; 2];
        let unit = self.unit(idx);
        self.spawn(Request::Black { unit, fill: true });
    }

    pub fn next(&mut self) {
        if let Some(p) = self.flow.next(&*self, &self.pos) {
            self.go(p);
        }
    }

    pub fn back(&mut self) {
        if self.pos.step == "extras" {
            self.go(Pos::new("welcome", None));
            return;
        }
        if let Some(p) = self.flow.prev(&*self, &self.pos) {
            self.go(p);
        }
    }

    /// Move to the first step of a screen's own steps that comes after `after`.
    fn step_count(&self) -> (usize, usize) {
        self.flow.index_of(self, &self.pos)
    }

    /// The connected screen picked as the trusted one, when the kit has not calibrated it (not in this visit, and
    /// its history on the stick is empty): it is calibrated first.
    pub fn ref_needs_calibrating(&self) -> Option<usize> {
        if self.reference.unconnected || self.reference.saved.is_some() {
            return None;
        }
        let i = self.reference.idx?;
        let d = self.displays.get(i)?;
        (d.profile.is_none() && !d.installed && d.history.is_empty()).then_some(i)
    }

    pub fn ref_connected(&self) -> Option<usize> {
        if self.goal.as_deref() == Some("accurate") {
            return None;
        }
        self.reference.idx
    }

    // Job results.

    fn on_event(&mut self, e: Event) {
        match e {
            Event::Card(ask) => self.on_card(*ask),
            Event::Progress { idx: _, progress } => self.progress = Some(progress),
            Event::Note { idx, key } => {
                let line = self.texts.get(key);
                if let Some(d) = self.displays.get_mut(idx)
                    && !d.notes.contains(&line)
                {
                    d.notes.push(line);
                }
            }
            Event::Reading { idx, reading } => {
                self.busy_reads += 1;
                if let Some(d) = self.displays.get_mut(idx) {
                    d.trail.push(reading.uv);
                    if d.trail.len() > 6 {
                        d.trail.remove(0);
                    }
                    d.live = Some(reading);
                }
            }
            Event::Done { job, idx, result } => self.on_done(job, idx, result),
            Event::Surround { idx, on } => {
                self.overlays.retain(|o| o.kind != OverlayKind::White);
                if on {
                    self.overlays.push(Overlay {
                        idx,
                        kind: OverlayKind::White,
                        until: None,
                    });
                }
            }
        }
    }

    fn fail(&mut self, idx: usize, why: String) {
        let why = if self.cancel.load(Ordering::Relaxed) {
            self.t("stopped_by_you")
        } else {
            why
        };
        if let Some(d) = self.displays.get_mut(idx) {
            d.error = Some(why.clone());
        }
        self.note = Some(why);
    }

    fn on_done(&mut self, job: Job, idx: usize, result: Result<Outcome, String>) {
        self.drop_job_card();
        if self.busy == Some(job) {
            self.busy = None;
            self.progress = None;
            self.overlays.retain(|o| o.kind != OverlayKind::White);
            // The window was closed while this job ran: it has stopped and tidied up (the loader is back on, the
            // colour tool is gone), so the window can close now.
            if self.closing {
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        let out = match result {
            Ok(o) => o,
            Err(e) => {
                match job {
                    Job::Instruments => {}
                    Job::Detect => self.argyll_error = Some(e),
                    // The settings could not be saved (or the folder made): nothing is changed on this screen, the
                    // reason is shown, and the person goes back or stops rather than carrying on unprotected.
                    Job::Setup => {
                        self.displays[idx].setup_error = true;
                        self.fail(idx, e);
                    }
                    Job::EnableLoader => self.note = Some(e),
                    Job::GetTools => self.tools_error = Some(e),
                    Job::Ambient => self.comfort.ambient_error = Some(e),
                    Job::SetupCheck | Job::Fix => self.comfort.error = Some(e),
                    Job::PowerTest => self.stick.error = Some(e),
                    Job::Fingerprint => {
                        if self.measure_run.take().is_some() {
                            eprintln!("could not read the screen: {e}");
                            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        self.stick.error = Some(if self.cancel.load(Ordering::Relaxed) {
                            self.t("stopped_by_you")
                        } else {
                            e
                        })
                    }
                    Job::Lut => self.output.error = Some(e),
                    Job::Tv => self.tv_on_error(if self.cancel.load(Ordering::Relaxed) {
                        self.t("stopped_by_you")
                    } else {
                        e
                    }),
                    Job::Hdr => {
                        self.output.error = Some(if self.cancel.load(Ordering::Relaxed) {
                            self.t("stopped_by_you")
                        } else {
                            e
                        })
                    }
                    Job::DimmingBlack | Job::DimmingWhite => {
                        self.displays[idx].dimming = Dimming::Idle;
                        self.fail(idx, e);
                    }
                    Job::Read if self.stage_read_failed(e.clone()) => {}
                    Job::Read => {
                        self.auto_read = false;
                        self.fail(idx, e);
                    }
                    Job::Calibrate | Job::Verify if self.stage_retake() => {}
                    Job::Calibrate | Job::Verify if self.stage.is_some() => {
                        self.stage_end();
                        if job == Job::Calibrate {
                            self.displays[idx].profile = None;
                        }
                        self.fail(idx, e);
                    }
                    // The white could not be measured again: the nudge is applied but not stored as a target.
                    Job::Meter
                        if self
                            .fine
                            .as_ref()
                            .is_some_and(|f| f.phase == FinePhase::Measuring) =>
                    {
                        self.finish_fine("fine_not_measured");
                        self.fail(idx, e);
                    }
                    Job::White
                        if self
                            .fine
                            .as_ref()
                            .is_some_and(|f| f.phase == FinePhase::Applying) =>
                    {
                        self.finish_fine("fine_not_applied");
                        self.fail(idx, e);
                    }
                    Job::Calibrate => {
                        self.fail(idx, e);
                        self.displays[idx].profile = None;
                    }
                    _ => self.fail(idx, e),
                }
                return;
            }
        };
        match out {
            Outcome::Detected(d) => self.on_detected(*d),
            Outcome::Instruments(list) => {
                if list.first() != self.instruments.first() {
                    self.instrument_since = Instant::now();
                }
                self.instruments = list;
                self.instrument_poll = Some(Instant::now());
            }
            Outcome::Setup(info) => {
                let d = &mut self.displays[idx];
                d.setup_done = true;
                d.ddc = Some(info);
                self.batch_done(idx, true);
            }
            Outcome::Ambient(lux) => self.on_ambient(lux),
            Outcome::Lut(done) => self.on_lut(idx, *done),
            Outcome::Hdr(m) => self.on_hdr(idx, *m),
            Outcome::Tv(v) => self.on_tv(v),
            Outcome::Checked(report) => self.comfort.report = Some(*report),
            Outcome::PowerTest(done) => self.on_power_test(*done),
            Outcome::Fingerprint(done) => {
                self.print_measure_run(&done);
                self.on_fingerprint(*done);
            }
            Outcome::Fixed(lines) => {
                self.comfort.lines = lines;
                // What was changed is looked at again, so the screen of the check shows how it stands now.
                if self.pos.step == "screens" {
                    self.spawn(Request::Detect);
                } else if self.comfort.tool == Some(comfort::Tool::Setup)
                    || self.pos.step == "welcome"
                {
                    // (The welcome screen's "since last time" is drawn from the same look.)
                    self.start_setup_check();
                }
            }
            Outcome::Reading(r) if job == Job::Meter => self.on_meter(idx, r),
            Outcome::Point(rd) => self.on_point(idx, rd),
            Outcome::Reading(r) if job == Job::Read && self.stage_reading(r.nits) => {}
            Outcome::Reading(r) => {
                if self.pos.step == "ref_measure" {
                    self.reference.reading = Some(r);
                } else if let Some(d) = self.displays.get_mut(idx) {
                    d.trail.push(r.uv);
                    if d.trail.len() > 6 {
                        d.trail.remove(0);
                    }
                    d.live = Some(r);
                    self.last_read = Some(Instant::now());
                }
            }
            Outcome::Quick { analysis, .. } => self.on_quick(idx, *analysis),
            Outcome::Black(v) => self.on_black(job, idx, v),
            Outcome::Adjusted {
                reading,
                reached,
                changes,
                note,
                kept,
            } => {
                let d = &mut self.displays[idx];
                if let Some(r) = reading {
                    d.live = Some(r);
                }
                // The latest save result of this screen's loops (a later one that had nothing to save says nothing).
                if kept
                    .as_ref()
                    .is_some_and(|k| *k != crate::changes::Kept::NotNeeded)
                {
                    d.kept = kept;
                }
                d.changes.extend(changes);
                if job == Job::Brightness {
                    d.brightness_reached = Some(reached);
                } else {
                    d.white_reached = Some(reached);
                }
                if let Some(n) = note {
                    self.note = Some(self.texts.get(&n));
                }
                // Setting the white moves the brightness on some monitors (on a Samsung G93SC it rose by a third as
                // blue came down). When it has left the band, the brightness step runs once more before measuring.
                if job == Job::White
                    && self.fine.is_none()
                    && self.pos.step == "white"
                    && !self.rebrightened.contains(&idx)
                    && let (Some(r), Some(goal)) = (reading, self.goal_nits(idx))
                    && (r.nits - goal).abs() > goal * self.pipe.brightness_band_pct / 100.0
                    && self.displays[idx]
                        .ddc
                        .as_ref()
                        .is_some_and(|d| d.has_code(0x10))
                {
                    self.rebrightened.push(idx);
                    self.displays[idx].brightness_reached = None;
                    self.go(Pos::new("brightness", Some(idx)));
                    self.note = Some(self.t("white_moved_brightness"));
                    return;
                }
                if self.fine.is_none() {
                    self.batch_done(idx, reached);
                }
                // By-eye fine-tune, gains route: the white has moved, so read it again and keep what it reads.
                if job == Job::White
                    && let Some(f) = &mut self.fine
                    && f.phase == FinePhase::Applying
                {
                    f.phase = FinePhase::Measuring;
                    let unit = self.unit(idx);
                    self.spawn(Request::Meter(unit));
                }
            }
            Outcome::Calibrated { profile, cal } => {
                let d = &mut self.displays[idx];
                d.profile = Some(profile);
                d.cal = Some(cal);
                sys::chime();
                self.next();
            }
            Outcome::Verified {
                analysis,
                installed,
                loader_off,
            } => {
                self.stage_end();
                let d = &mut self.displays[idx];
                d.after = Some(*analysis);
                d.installed = installed;
                d.loader_off = loader_off;
                self.loader_admin_needed |= loader_off;
                if !installed {
                    d.notes.push(self.texts.get("note_not_installed"));
                }
                self.record_check(idx);
                if installed {
                    self.assign_slot(idx);
                }
                // Batch mode skips each screen's "done" screen, so the screen is closed here.
                if self.is_batch() {
                    self.displays[idx].finished = true;
                    if let Some(dirs) = self.displays[idx].dirs.clone() {
                        let _ = crate::changes::ChangeLog::for_display(&dirs)
                            .complete_session(&self.session_id);
                    }
                }
                sys::chime();
                self.next();
                if self.pos.step == "finish" {
                    self.write_report();
                }
            }
            Outcome::Undone(lines) => {
                if let Some(d) = self.displays.get_mut(idx) {
                    d.undone.extend(lines);
                    d.error = None;
                }
                self.refresh_wrong();
            }
            Outcome::Loader(state) => {
                for d in &mut self.displays {
                    d.loader_off = state == Some(false);
                }
                self.loader_admin_needed = state == Some(false);
            }
            Outcome::Tools => {
                self.tools_error = None;
                self.argyll_error = None;
                self.detected = false;
                self.spawn(Request::Detect);
            }
        }
    }

    fn on_detected(&mut self, d: Detected) {
        self.detected = true;
        self.argyll_error = d.argyll_error;
        self.instruments = d.instruments;
        self.instrument_since = Instant::now();
        let old: Vec<(String, String, bool)> = self
            .displays
            .iter()
            .map(|s| (s.d.monitor_id(), s.d.instance.clone(), s.ticked))
            .collect();
        let n_ours = d.displays.len();
        self.displays = d
            .displays
            .into_iter()
            .map(|disp| {
                let mut s = DState::new(disp);
                s.monitor = data::monitor_for(&self.monitors, &s.d)
                    .and_then(|m| self.monitors.iter().position(|x| std::ptr::eq(x, m)));
                s.argyll_no =
                    crate::argyll::match_display(&d.argyll_displays, &s.d).or_else(|| {
                        // One screen on each side can only be the same screen.
                        (n_ours == 1 && d.argyll_displays.len() == 1)
                            .then(|| d.argyll_displays[0].no)
                    });
                // Identical monitors share an id, so the connection tells them apart within this session.
                s.ticked = old
                    .iter()
                    .find(|(id, inst, _)| *id == s.d.monitor_id() && *inst == s.d.instance)
                    .is_some_and(|(_, _, t)| *t)
                    && s.argyll_no.is_some();
                s
            })
            .collect();
        // Friendly names: the person's own, else the library's, else the system's; two alike get "2".
        // The name is kept the first time a screen is seen (by its key, which includes the connection for monitors
        // that share a serial), so two identical monitors keep their own names whatever order they are listed in.
        let library_names: Vec<Option<String>> = self
            .displays
            .iter()
            .map(|s| {
                s.monitor
                    .and_then(|m| self.monitors.get(m))
                    .map(|m| m.name.clone())
            })
            .collect();
        let shown = self.shot.is_none();
        let discs: Vec<Display> = self.displays.iter().map(|s| s.d.clone()).collect();
        let names = naming::assign_names(
            &discs,
            &library_names,
            &mut self.user_names,
            &self.naming,
            shown,
        );
        for (s, n) in self.displays.iter_mut().zip(names) {
            s.friendly = n;
            // A screen the kit does not know starts with the panel type its colours suggest, if they say anything.
            if s.monitor.is_none()
                && s.tech.is_none()
                && let Some(e) = &s.d.edid
            {
                s.tech = data::library().infer_tech(&e.primaries);
            }
        }
        self.ccss_warnings = self
            .displays
            .iter()
            .filter_map(|s| self.monitors.get(s.monitor?))
            .filter_map(|m| {
                data::ccss_missing(m).map(|f| {
                    self.tf(
                        "warn_ccss_missing",
                        &[("file", f), ("name", m.name.clone())],
                    )
                })
            })
            .collect();
        // One screen alone is ticked for the person: nothing else to choose.
        if self.displays.len() == 1 && self.displays[0].argyll_no.is_some() {
            self.displays[0].ticked = true;
        }
        // "Since last time": once per start, look at the screens against what the kit last left on them (reads only).
        if !self.startup_checked && !self.displays.is_empty() && self.shot.is_none() {
            self.startup_checked = true;
            if let Some(n) = self.measure_run {
                self.start_measure_run(n);
            } else {
                self.start_setup_check();
            }
        }
    }

    fn on_quick(&mut self, idx: usize, a: Analysis) {
        match self.quick_for {
            QuickFor::Hang => {
                self.displays[idx].before = Some(a);
                self.next();
            }
            QuickFor::Reference => {
                self.reference.reading = Some(Reading {
                    nits: a.white_nits,
                    xy: a.white_xy,
                    uv: a.white_uv,
                    duv: a.duv,
                });
                self.reference.analysis = Some(a);
            }
            QuickFor::Check => {
                self.displays[idx].before = Some(a);
                self.rank_best();
            }
            // The hang step's full reading stays the report's "before".
            QuickFor::Limits => {
                self.displays[idx].before.get_or_insert(a);
            }
            QuickFor::Screen => self.on_check(idx, a),
        }
    }

    fn on_black(&mut self, job: Job, idx: usize, v: f64) {
        if job == Job::DimmingBlack {
            self.displays[idx].black[0] = Some(v);
            // The second reading needs a white surround; the window behind the patch is drawn here.
            self.overlays.push(Overlay {
                idx,
                kind: OverlayKind::White,
                until: None,
            });
            let unit = self.unit(idx);
            self.spawn(Request::Black { unit, fill: false });
        } else {
            let d = &mut self.displays[idx];
            d.black[1] = Some(v);
            let (a, b) = (d.black[0].unwrap_or(0.0), v);
            // The same black either way: within 0.02 cd/m2, or 25 % of the lower one.
            let same = (a - b).abs() <= 0.02f64.max(0.25 * a.min(b));
            d.dimming = if same {
                Dimming::Passed
            } else {
                Dimming::Failed
            };
        }
    }

    /// Rank the screens by their quick check and the known-models data; pick the best.
    fn rank_best(&mut self) {
        let mut rows = vec![];
        for (i, d) in self.displays.iter().enumerate() {
            if !d.ticked {
                continue;
            }
            let Some(a) = &d.before else { continue };
            let known = data::known_for(&self.known, self.monitor_of(i), &d.d.name)
                .into_iter()
                .find(|k| k.accuracy_score.is_some());
            // Evenness: this visit's check, else the last one kept in the screen's history.
            let evenness = d.even.summary.as_ref().map(|s| s.score).or_else(|| {
                history::last(&d.history, "evenness")
                    .and_then(|e| e.evenness.as_ref())
                    .map(|s| s.score)
            });
            let Some(cfg) = &self.match_cfg else { continue };
            let gamma = self.goal_for(i).gamma();
            let (s, why) = matching::score(cfg, a, known, evenness, gamma);
            rows.push((i, s, why));
        }
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        self.best = rows;
    }

    // The bottom bar.

    fn long_job_running(&self) -> bool {
        self.busy.is_some_and(|j| {
            !matches!(
                j,
                Job::Detect
                    | Job::Instruments
                    | Job::Setup
                    | Job::Undo
                    | Job::SetupCheck
                    | Job::PowerTest
                    | Job::Fix
                    | Job::Lut
            )
        })
    }

    fn bar(&self) -> Bar {
        let mut b = Bar::default();
        let step = self.pos.step.clone();
        let idx = self.pos.display;
        let can_back = self.flow.prev(self, &self.pos).is_some() && step != "welcome";
        if can_back {
            b.back = Some("btn_back");
        }
        let cont = (self.t("btn_continue"), Act::Next, true);
        b.primary = Some(cont.clone());
        let d = idx.and_then(|i| self.displays.get(i));
        let busy = self.is_busy();
        match step.as_str() {
            "mode_choice" => {
                b.back = None;
                b.primary = Some((
                    self.t("btn_continue"),
                    Act::ModeContinue,
                    !paths::translocated(),
                ));
                if self.install.status.installed {
                    b.secondary = Some((self.t("btn_open_installed"), Act::OpenInstalled));
                }
            }
            "install" => {
                b.back = Some("btn_back");
                let label = if self.install.status.installed {
                    self.t("btn_update_install")
                } else {
                    self.t("btn_install_now")
                };
                b.primary = Some((label, Act::RunInstall, !self.install.busy()));
                if self.install.status.installed
                    && self.install.status.mode != paths::RunMode::Installed
                {
                    b.secondary = Some((self.t("btn_open_installed"), Act::OpenInstalled));
                }
            }
            "palette" => {
                b.back = Some("btn_back");
                b.primary = Some((
                    self.t("btn_measure_palette"),
                    Act::MeasurePalette,
                    !self.palette.busy() && self.detected && !self.displays.is_empty(),
                ));
            }
            "welcome" => {
                b.primary = Some((
                    self.t("btn_start"),
                    Act::Next,
                    self.detected
                        && !busy
                        && self.load_error.is_none()
                        && self.argyll_error.is_none()
                        && !paths::translocated(),
                ));
                if !paths::translocated() {
                    b.secondary = Some((self.t("btn_extras"), Act::OpenExtras));
                }
            }
            "extras" => {
                b.back = Some("btn_back");
                b.primary = None;
            }
            "plug_in" => {
                b.primary = Some((
                    self.t("btn_continue"),
                    Act::Next,
                    !self.instruments.is_empty(),
                ));
            }
            "goal" => b.primary = Some((self.t("btn_continue"), Act::Next, self.goal.is_some())),
            "screens" => {
                let n = self.displays.iter().filter(|d| d.ticked).count();
                b.primary = Some((self.t("btn_continue"), Act::Next, n > 0));
                if n == 0 {
                    b.hint = Some(self.t("screens_none_ticked"));
                }
            }
            "ref_pick" => {
                let ok = self.reference.saved.is_some()
                    || (self.reference.kind.is_some()
                        && (self.reference.idx.is_some() || self.reference.unconnected));
                // A connected screen that the kit has not calibrated is calibrated first, then it is the goal.
                b.primary = if self.ref_needs_calibrating().is_some() {
                    Some((self.t("btn_calibrate_first"), Act::CalibrateRefFirst, ok))
                } else {
                    Some((self.t("btn_continue"), Act::Next, ok))
                };
            }
            "ref_measure" => {
                if self.reference.reading.is_some() {
                    b.primary = Some((self.t("btn_use_goal"), Act::Next, !busy));
                } else {
                    b.primary = Some((self.t("btn_measure"), Act::RefMeasure, !busy));
                }
            }
            "quick_check" => {
                if d.is_some_and(|d| d.before.is_some()) {
                    b.primary = Some((self.t("btn_continue"), Act::Next, !busy));
                } else {
                    b.primary = Some((self.t("btn_start_check"), Act::QuickCheck, !busy));
                }
            }
            "best_pick" => {
                b.primary = Some((
                    self.t("btn_match_others"),
                    Act::UseBest,
                    !self.best.is_empty(),
                ));
                b.secondary = Some((self.t("btn_use_different"), Act::UseDifferent));
            }
            "monitor_setup" => {
                b.primary = Some((
                    self.t("btn_done"),
                    Act::Next,
                    d.is_some_and(|d| d.setup_done),
                ));
                if d.is_some_and(|d| d.setup_error) && !busy {
                    b.secondary = Some((self.t("btn_try_again"), Act::RetrySetup));
                }
            }
            "hang" => {
                b.primary = Some((self.t("btn_in_place"), Act::InPlace, !busy));
            }
            "dimming_check" => match d.map(|d| d.dimming) {
                Some(Dimming::Failed) => {
                    b.primary = Some((self.t("btn_check_again"), Act::CheckDimming, !busy));
                    b.secondary = Some((self.t("btn_carry_on_anyway"), Act::CarryOnDimming));
                }
                Some(Dimming::Passed | Dimming::Skipped) => {}
                _ => b.primary = None,
            },
            "meter_check" => {
                if d.is_some_and(|d| d.meter.is_some()) {
                    b.primary = Some((self.t("btn_continue"), Act::Next, !busy));
                } else {
                    b.primary = Some((self.t("btn_read_it"), Act::MeterRead, !busy));
                    b.secondary = Some((self.t("btn_leave_out"), Act::MeterSkip));
                }
            }
            "fine_tune" => match self.fine.as_ref().map(|f| (f.phase, f.viewers.is_empty())) {
                Some((FinePhase::Nudging, true)) | None => {
                    b.primary = Some((self.t("btn_looks_same"), Act::FineSame, !busy));
                    b.secondary = Some((self.t("btn_leave_as_is"), Act::FineSkip));
                }
                Some((FinePhase::Nudging, false)) => {
                    b.primary = Some((self.t("btn_apply_change"), Act::FineApply, !busy));
                    b.secondary = Some((self.t("btn_leave_as_is"), Act::FineSkip));
                }
                Some((FinePhase::Applying | FinePhase::Measuring, _)) => b.primary = None,
                Some((FinePhase::Done, _)) => {}
            },
            "evenness" => {
                if d.is_some_and(|d| d.even.summary.is_some()) {
                    b.primary = Some((self.t("btn_continue"), Act::Next, !busy));
                } else {
                    b.primary = Some((self.t("btn_it_is_there"), Act::EvenMeasure, !busy));
                    if d.is_some_and(|d| d.even.readings.is_empty()) {
                        b.secondary = Some((self.t("btn_skip_step"), Act::Next));
                    }
                }
            }
            "ref_limits" => b.primary = Some((self.t("btn_match_possible"), Act::Next, !busy)),
            "hdr" | "lut" => b.primary = Some((self.t("btn_done"), Act::Next, !busy)),
            "tv_setup" => {
                b.primary = Some((self.t("btn_continue"), Act::Next, self.tv.chosen.is_some()));
                if self.tv.chosen.is_none() {
                    b.hint = Some(self.t("tv_pick_hint"));
                }
            }
            "tv_patterns" | "tv_meter" => {
                b.primary = Some((self.t("btn_continue"), Act::Next, !busy))
            }
            "tv_control" => b.primary = Some((self.t("btn_continue"), Act::Next, !busy)),
            "tv_done" => {
                b.back = None;
                b.primary = Some((self.t("btn_quit"), Act::Quit, true));
            }
            "brightness" | "white" => {
                b.primary = Some((self.t("btn_continue"), Act::Next, !busy));
            }
            "measure" | "verify" => b.primary = None,
            "screen_done" => {
                let last = self
                    .flow
                    .next(self, &self.pos)
                    .is_some_and(|p| p.step == "finish");
                b.secondary = Some((self.t("btn_measure_again"), Act::Remeasure));
                b.primary = Some((
                    if last {
                        self.t("btn_finish")
                    } else {
                        let next = self
                            .flow
                            .next(self, &self.pos)
                            .and_then(|p| p.display)
                            .map(|i| self.name_of(i));
                        self.tf("btn_next_screen", &[("name", next.unwrap_or_default())])
                    },
                    Act::FinishScreen,
                    !busy,
                ));
            }
            "finish" => {
                b.back = None;
                // The trusted screen was calibrated first: the others are matched to it next.
                b.primary = if self.match_after.is_some() {
                    Some((self.t("btn_match_others"), Act::MatchOthers, !busy))
                } else {
                    Some((self.t("btn_quit"), Act::Quit, true))
                };
            }
            _ => {}
        }
        if self.long_job_running() {
            b.back = Some("btn_stop");
            b.secondary = None;
        }
        if step == "white" && !busy {
            b.secondary = Some((self.t("btn_skip_step"), Act::Next));
        }
        b
    }

    fn act(&mut self, a: Act) {
        let idx = self.pos.display;
        match a {
            Act::Next => self.next(),
            Act::CalibrateRefFirst => {
                if let Some(i) = self.ref_needs_calibrating() {
                    let ticks: Vec<bool> = self.displays.iter().map(|d| d.ticked).collect();
                    for (n, d) in self.displays.iter_mut().enumerate() {
                        d.ticked = n == i;
                    }
                    self.match_after = Some((i, ticks));
                    self.goal = Some("accurate".into());
                    self.go(Pos::new("target", None));
                }
            }
            Act::MatchOthers => {
                if let Some((i, ticks)) = self.match_after.take() {
                    for (d, t) in self.displays.iter_mut().zip(ticks) {
                        d.ticked = t;
                    }
                    self.goal = Some("match".into());
                    self.reference.idx = Some(i);
                    self.reference.unconnected = false;
                    self.reference.saved = None;
                    self.reference.reading = None;
                    self.reference.analysis = None;
                    self.go(Pos::new("ref_measure", None));
                }
            }
            Act::Back => {
                if matches!(self.pos.step.as_str(), "install" | "palette") {
                    self.go(Pos::new("welcome", None));
                } else {
                    self.back();
                }
            }
            Act::MeasurePalette => self.start_palette_measure(),
            Act::ModeContinue => match self.install.pick {
                install_ui::StartPick::Portable => self.go(Pos::new("welcome", None)),
                install_ui::StartPick::Install => {
                    self.install.refresh();
                    self.go(Pos::new("install", None));
                }
            },
            Act::RunInstall => self.start_install(),
            Act::OpenInstalled => self.open_installed_and_quit(),
            Act::OpenExtras => self.go(Pos::new("extras", None)),
            Act::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Act::Stop => self.confirm_stop = true,
            Act::OpenReport => {
                if let Some(p) = self.latest_report() {
                    let _ = sys::open_path(&p);
                }
            }
            Act::InPlace => {
                if let Some(i) = idx {
                    // Before any monitor change: this reading is the report's "before".
                    self.quick_for = QuickFor::Hang;
                    let unit = self.unit(i);
                    let pipe = self.pipe.clone();
                    self.displays[i].error = None;
                    // The reading starts: black over the rest of this screen, taskbar included.
                    self.cover_measured(i);
                    self.spawn(Request::Before(unit, pipe));
                }
            }
            Act::QuickCheck => {
                if let Some(i) = idx {
                    self.quick_for = QuickFor::Check;
                    let unit = self.unit(i);
                    let pipe = self.pipe.clone();
                    self.spawn(Request::Quick(unit, pipe));
                }
            }
            Act::RefMeasure => {
                self.quick_for = QuickFor::Reference;
                let i = self.reference.idx.unwrap_or(0);
                if self.reference.unconnected || self.displays.get(i).is_none() {
                    let ccss = self
                        .reference
                        .kind
                        .and_then(|k| self.kinds.get(k))
                        .and_then(|k| data::ccss_for_tech(&k.tech, &self.panels));
                    let mut unit = Unit {
                        idx: 0,
                        display: Display::default(),
                        argyll_no: 1,
                        instrument: self.instruments.first().map_or(1, |x| x.0),
                        observer: self.observer_flag(ccss.as_deref()),
                        ccss,
                        run_dir: self.session_dir.clone(),
                        allowed: None,
                        caps: None,
                        // Another device's screen: nothing here is written to a monitor.
                        save: false,
                        gains: GainRules::default(),
                        ctx: jobs::Ctx::default(),
                    };
                    unit.idx = 0;
                    self.spawn(Request::Spot(unit));
                } else {
                    let mut unit = self.unit(i);
                    if let Some(k) = self.reference.kind.and_then(|k| self.kinds.get(k)) {
                        unit.ccss = data::ccss_for_tech(&k.tech, &self.panels).or(unit.ccss);
                        unit.observer = self.observer_flag(unit.ccss.as_deref());
                    }
                    let pipe = self.pipe.clone();
                    self.spawn(Request::Quick(unit, pipe));
                }
            }
            Act::UseBest => self.accept_best(),
            Act::UseDifferent => self.best_choosing = !self.best_choosing,
            Act::CheckDimming => {
                if let Some(i) = idx {
                    self.displays[i].error = None;
                    self.start_dimming(i);
                }
            }
            Act::RetrySetup => {
                self.ensure_run_dirs();
                self.on_enter();
            }
            Act::CarryOnDimming => {
                if let Some(i) = idx {
                    self.displays[i].dimming = Dimming::Skipped;
                    self.displays[i]
                        .notes
                        .push(self.texts.get("note_dimming_skipped"));
                    self.next();
                }
            }
            Act::Remeasure => {
                if let Some(i) = idx {
                    self.archive_round(i);
                    let d = &mut self.displays[i];
                    d.profile = None;
                    d.cal = None;
                    d.after = None;
                    d.validation = None;
                    d.wants_evenness = false;
                    d.wants_fine_tune = false;
                    d.installed = false;
                    self.comfort.reset(i);
                    self.output.reset(i);
                    d.error = None;
                    d.finished = false;
                    d.rounds += 1;
                    self.go(Pos::new("measure", Some(i)));
                }
            }
            Act::EvenMeasure => {
                if let Some(i) = idx {
                    self.even_measure(i);
                }
            }
            Act::WantFineTune => {
                if let Some(i) = idx {
                    self.displays[i].wants_fine_tune = true;
                    self.fine = None;
                    self.go(Pos::new("fine_tune", Some(i)));
                }
            }
            Act::WantEvenness => {
                if let Some(i) = idx {
                    let d = &mut self.displays[i];
                    d.wants_evenness = true;
                    d.even = EvenRun::default();
                    self.go(Pos::new("evenness", Some(i)));
                }
            }
            Act::MeterRead => {
                if let Some(i) = idx {
                    self.displays[i].error = None;
                    let unit = self.unit(i);
                    self.spawn(Request::Meter(unit));
                }
            }
            Act::MeterSkip => {
                if let Some(i) = idx {
                    self.displays[i].meter_skipped = true;
                    self.next();
                }
            }
            Act::FineSame => self.fine_same(),
            Act::FineApply => self.fine_apply(),
            Act::FineSkip => {
                if let Some(i) = idx {
                    self.finish_fine("fine_skipped");
                    self.displays[i].wants_fine_tune = false;
                    self.next();
                }
            }
            Act::FinishScreen => {
                if let Some(i) = idx {
                    self.displays[i].finished = true;
                    // The visit for this screen is closed: quitting from here on is not a crash.
                    if let Some(dirs) = self.displays[i].dirs.clone() {
                        let _ = crate::changes::ChangeLog::for_display(&dirs)
                            .complete_session(&self.session_id);
                    }
                }
                self.next();
                if self.pos.step == "finish" {
                    self.write_report();
                }
            }
        }
    }

    /// Move the files of an earlier measurement into `previous-N`, so nothing is overwritten or lost.
    fn archive_round(&self, idx: usize) {
        let Some(dir) = self.displays[idx].run_dir.clone() else {
            return;
        };
        let to = dir.join(format!("previous-{}", self.displays[idx].rounds + 1));
        if std::fs::create_dir_all(&to).is_err() {
            return;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if e.path().is_file() && (n.starts_with("calibration") || n.starts_with("read-")) {
                    let _ = std::fs::rename(e.path(), to.join(&n));
                }
            }
        }
    }

    fn accept_best(&mut self) {
        if let Some((first, _, _)) = self.best.first() {
            let i = self.reference.idx.unwrap_or(*first);
            self.set_reference_from_best(i);
            self.best_choosing = false;
            self.next();
        }
    }

    fn set_reference_from_best(&mut self, i: usize) {
        self.reference.idx = Some(i);
        self.reference.unconnected = false;
        self.reference.analysis = self.displays[i].before.clone();
        self.reference.reading = self.reference.analysis.as_ref().map(|a| Reading {
            nits: a.white_nits,
            xy: a.white_xy,
            uv: a.white_uv,
            duv: a.duv,
        });
        self.displays[i].ticked = true;
    }

    pub fn latest_report(&self) -> Option<PathBuf> {
        if let Some(p) = &self.report_path {
            return Some(p.clone());
        }
        // The newest report of any screen: `Displays/<Name>/Reports/<date> <Target>.html` sorts by date.
        let mut best: Option<PathBuf> = None;
        for e in std::fs::read_dir(paths::displays_dir()).ok()?.flatten() {
            let Ok(rd) = std::fs::read_dir(e.path().join("Reports")) else {
                continue;
            };
            for r in rd.flatten() {
                let p = r.path();
                if p.extension().is_some_and(|x| x == "html")
                    && best.as_ref().is_none_or(|b| &p > b)
                {
                    best = Some(p);
                }
            }
        }
        best
    }

    /// The report page for the whole visit, and the machine-readable copy beside it.
    pub fn write_report(&mut self) {
        // What the room step left undone is said in the report, as the room screen promises.
        let r = &self.room;
        let mut room_notes: Vec<String> = vec![];
        let mut skipped = |done: bool, key: &str| {
            if !done {
                room_notes.push(self.texts.get(key));
            }
        };
        skipped(
            r.warmup_started.is_some() || r.warmup_skipped,
            "note_room_warmup",
        );
        skipped(r.dimmed, "note_room_dim");
        if cfg!(target_os = "macos") {
            skipped(
                r.true_tone_off && r.night_shift_off && r.auto_brightness_off,
                "note_room_mac",
            );
        } else {
            skipped(r.night_off, "note_room_night");
        }
        if let Some(lux) = self.comfort.room_lux {
            room_notes.push(self.tf("note_room_lux", &[("lux", format!("{lux:.0}"))]));
        }
        let displays: Vec<DisplayResult> = self
            .displays
            .iter()
            .enumerate()
            .filter(|(_, d)| d.ticked && d.setup_done)
            .map(|(i, d)| DisplayResult {
                name: d.friendly.clone(),
                monitor_id: d.d.monitor_id(),
                target: self.target_words(i),
                before: d.before.clone(),
                after: d.after.clone(),
                changes: d.changes.clone(),
                matched_to: self
                    .ref_connected()
                    .filter(|r| *r != i)
                    .map(|r| self.tf("matched_to_line", &[("name", self.name_of(r))])),
                notes: d.notes.iter().chain(room_notes.iter()).cloned().collect(),
                drift: d.drift.clone(),
                goal_xy: (self.goal.as_deref() != Some("accurate")
                    && self.ref_connected() != Some(i))
                .then(|| self.goal_for(i).white_xy),
                validation: d.validation.clone(),
                evenness: d.even.summary.clone(),
                meter: d.meter.clone(),
                observer: self
                    .observers
                    .get(&self.observer_id)
                    .map(|o| o.label.clone()),
                correction: Some(references::correction_label(&self.correction_name(i)))
                    .filter(|c| !c.is_empty()),
                gamut_chart: self.observers.default == self.observer_id,
                aim: Some(self.aim(i)),
                profile: d
                    .profile
                    .as_ref()
                    .filter(|_| d.installed)
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().into_owned()),
                before_note: None,
            })
            .collect();
        let a = Assessment {
            created: results::timestamp(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            displays,
        };
        let dir = RunDir {
            path: self.session_dir.clone(),
        };
        if std::fs::create_dir_all(&dir.path).is_ok() {
            let _ = dir.save_assessment(&a);
            self.report_path = dir.write_report(&a).ok();
        }
        // Every calibrated screen also keeps the visit's report in its own Reports folder:
        // `<YYYY-MM-DD> <Target>.html` (" 2" when there already is one).
        if let Some(src) = self.report_path.clone() {
            let target = self.target().map(|t| t.title.clone()).unwrap_or_default();
            for d in self.displays.iter().filter(|d| d.ticked) {
                let Some(dirs) = &d.dirs else { continue };
                let name = self
                    .naming
                    .report_file(chrono::Local::now().date_naive(), &target);
                let stem = name.trim_end_matches(".html").to_string();
                let dir = dirs.reports();
                let file = self.naming.unique_file(&[&dir], &stem, "html");
                if std::fs::create_dir_all(&dir).is_ok() {
                    let _ = std::fs::copy(&src, dir.join(file));
                }
            }
        }
    }

    /// Put back one start-up recovery item, after its sheet's confirm was held for `held_ms`. A screen that is not
    /// connected is not touched: its item says so and stays for the next start.
    pub(super) fn recover_item(&mut self, item: usize, held_ms: u32) {
        let displays = crate::display::list().unwrap_or_default();
        let argyll = crate::argyll::list_displays().unwrap_or_default();
        let monitors = &self.monitors;
        let Some(it) = self.recover.as_mut().and_then(|r| r.get_mut(item)) else {
            return;
        };
        if it.result.is_some() {
            return;
        }
        let (id, instance) = it
            .pending
            .device_key
            .split_once('#')
            .unwrap_or((it.pending.device_key.as_str(), ""));
        // The same screen, never another one that only looks like it: more than one candidate on another
        // connection is not a match.
        let Some(disp) = crate::display::find_saved(&displays, id, instance) else {
            it.result = Some(Err(self.texts.get("recover_not_connected")));
            return;
        };
        let Some(no) = crate::argyll::match_display(&argyll, disp) else {
            it.result = Some(Err(self.texts.get("recover_not_connected")));
            return;
        };
        // The monitor's own data file narrows which settings may be written back, as in a normal undo.
        let allowed = data::monitor_for(monitors, disp).and_then(|m| m.write_codes());
        let unit = Unit {
            idx: 0,
            display: disp.clone(),
            argyll_no: no,
            instrument: 1,
            ccss: None,
            observer: None,
            run_dir: std::path::PathBuf::new(),
            allowed,
            caps: None,
            // Values put back at start-up are kept by the monitor too, as in a normal undo.
            save: crate::persist_cli::save_wanted(disp, monitors, None),
            gains: GainRules::default(),
            ctx: jobs::Ctx {
                name: it.pending.device_name.clone(),
                key: id.to_string(),
                dirs: None,
                session: "recovery".to_string(),
                target: String::new(),
                gate: jobs::Gate::default(),
                tone_note: None,
                place: jobs::Place::default(),
            },
        };
        let log = crate::changes::ChangeLog::open(&it.pending.log_path);
        let scope = crate::undo::Scope::Rows(it.pending.ids.clone());
        let mut r = if it.pending.ids.is_empty() {
            Ok(Vec::new())
        } else {
            jobs::undo_log(&unit, log, &scope, held_ms)
                .map_err(|e| format!("{e:#}"))
                .and_then(jobs::UndoReport::into_result)
        };
        // A before/after look that was left showing "how it was" goes back to "how it is now".
        if let Some(p) = it.pending.preview {
            let log = crate::changes::ChangeLog::open(&it.pending.log_path);
            match jobs::show_after(&unit, log, p) {
                Ok(l) => {
                    if let Ok(v) = &mut r {
                        v.extend(l);
                    }
                }
                Err(e) => r = Err(format!("{e:#}")),
            }
        }
        it.result = Some(r);
    }
}

fn placeholder_pipeline() -> Pipeline {
    Pipeline {
        quality: 'm',
        refine_rounds: 0,
        expected_measurements: 270,
        minutes_per_calibration: 14,
        brightness_band_pct: 5.0,
        brightness_rounds: 6,
        white_rounds: 5,
        white_goal_duv: 0.004,
        white_gain_exponent: 2.0,
        default_nits: 120.0,
        warmup_default_minutes: 30,
        read_pause_ms: 600,
        warmup_minutes: BTreeMap::new(),
        stage: vec![],
        verdict: vec![],
    }
}

impl FlowContext for App {
    fn goal(&self) -> Option<&str> {
        self.goal.as_deref()
    }

    fn work_displays(&self) -> Vec<usize> {
        let r = self.ref_connected();
        self.displays
            .iter()
            .enumerate()
            .filter(|(i, d)| d.ticked && Some(*i) != r)
            .map(|(i, _)| i)
            .collect()
    }

    fn all_displays(&self) -> Vec<usize> {
        self.displays
            .iter()
            .enumerate()
            .filter(|(_, d)| d.ticked)
            .map(|(i, _)| i)
            .collect()
    }

    fn condition(&self, name: &str, display: usize) -> bool {
        let Some(d) = self.displays.get(display) else {
            return false;
        };
        match name {
            "needs_dimming_check" => match self.monitor_of(display) {
                Some(m) => m.traps.local_dimming,
                None => d.d.hdr.as_ref().is_some_and(|h| h.supported) && !d.d.built_in,
            },
            "has_white_control" => d.ddc.as_ref().is_some_and(DdcInfo::has_gains),
            "wants_fine_tune" => d.wants_fine_tune,
            "wants_evenness" => d.wants_evenness,
            "wants_compare" => self.comfort.wants_compare.contains(&display),
            "wants_apple" => self.comfort.wants_apple.contains(&display),
            "wants_lut" => self.output.wants_lut.contains(&display),
            "wants_hdr" => self.output.wants_hdr.contains(&display),
            "meter_check_due" => self.meter_check_due(display),
            _ => true,
        }
    }

    fn batch(&self) -> bool {
        self.is_batch()
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        self.frames += 1;
        // Closing the window mid-job would kill the worker before it can switch the Windows loader back on and
        // leave the colour tool running: stop the job first, then close.
        if ctx.input(|i| i.viewport().close_requested()) && self.is_busy() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.cancel.store(true, Ordering::Relaxed);
            self.closing = true;
            self.note = Some(self.t("closing_wait"));
        }
        while let Ok(e) = self.rx.try_recv() {
            self.on_event(e);
        }
        // Closing (once no job runs) and the end of a job that was stopped put the measuring screens back.
        if (ctx.input(|i| i.viewport().close_requested()) || self.closing) && !self.is_busy() {
            self.stage_end();
        }
        self.stage_tick();
        // The window goes dark while measuring so the program does not light the room.
        let measuring = (self.long_job_running()
            && matches!(self.pos.step.as_str(), "measure" | "verify"))
            || (self.pos.display.is_some()
                && self.displays.len() > 1
                && measuring::READING_STEPS.contains(&self.pos.step.as_str()));
        if measuring != self.dark_override {
            self.dark_override = measuring;
            ctx.set_theme(if measuring {
                egui::ThemePreference::Dark
            } else {
                egui::ThemePreference::System
            });
        }
        self.poll(ctx);
        self.install_poll();
        self.palette_poll();
        if self.palette_card_overlay(ui) {
            return;
        }
        if self.shot.is_some() && self.displays.first().is_some_and(|d| d.after.is_none()) {
            self.done_shot_fill();
        }
        self.shot_step(ctx);

        // Measuring mode: the window shows only the run (or, with one screen, covers the measured screen itself).
        if self.stage.is_some() {
            self.stage_ui(ui);
            self.show_overlays(ctx);
            self.changes_windows(ctx);
            return;
        }

        let p = theme::palette(ui.visuals().dark_mode);
        if self.recover.is_some() {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(p.page)
                        .inner_margin(Margin::symmetric(24, 8)),
                )
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.recover_screen(ui));
                });
            self.changes_windows(ctx);
            return;
        }
        let (n, total) = self.step_count();
        // Title area: the step's name (and the screen's, with several), the progress line under it; no step count.
        egui::Panel::top("strip")
            .exact_size(52.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.page)
                    .inner_margin(Margin::symmetric(24, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let t = theme::ty();
                    let name = self.t(&format!("{}_step", self.pos.step));
                    ui.label(RichText::new(name).size(t.button).semibold());
                    let screen = self
                        .pos
                        .display
                        .filter(|_| self.displays.len() > 1)
                        .and_then(|i| self.displays.get(i).map(|d| (i, d.friendly.clone())));
                    if let Some((i, friendly)) = &screen {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{friendly} ({})", i + 1))
                                    .size(t.small)
                                    .color(p.text2),
                            );
                        });
                    }
                });
            });
        egui::Panel::top("progress")
            .exact_size(3.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.page))
            .show(ui, |ui| {
                let f = if self.pos.step == "extras" {
                    0.0
                } else {
                    n as f32 / total.max(1) as f32
                };
                theme::progress_line(ui, "step_progress", f);
            });
        let bar = self.bar();
        let mut action: Option<Act> = None;
        // On a phone, Back would be crowded out by two buttons: it goes on a row of its own under them.
        let stacked = ui.available_width() < 520.0 && bar.secondary.is_some() && bar.back.is_some();
        egui::Panel::bottom("actions")
            .exact_size(if stacked { 116.0 } else { 64.0 })
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.page)
                    .inner_margin(Margin::symmetric(24, 12)),
            )
            .show(ui, |ui| {
                let full = ui.ctx().content_rect();
                theme::crisp_hline(
                    ui.painter(),
                    full.left(),
                    full.right(),
                    ui.max_rect().top() - 12.0,
                    p.hairline,
                );
                if stacked {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some((label, act, on)) = &bar.primary
                                && primary_button(ui, label, *on).clicked()
                            {
                                action = Some(*act);
                            }
                            if let Some((label, act)) = &bar.secondary
                                && secondary_button(ui, label, true).clicked()
                            {
                                action = Some(*act);
                            }
                            if let Some(h) = &bar.hint {
                                theme::meta(ui, h);
                            }
                        });
                    });
                    if let Some(k) = bar.back
                        && text_button(ui, &self.t(k)).clicked()
                    {
                        action = Some(if k == "btn_stop" {
                            Act::Stop
                        } else {
                            Act::Back
                        });
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    if let Some(k) = bar.back
                        && text_button(ui, &self.t(k)).clicked()
                    {
                        action = Some(if k == "btn_stop" {
                            Act::Stop
                        } else {
                            Act::Back
                        });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((label, act, on)) = &bar.primary
                            && primary_button(ui, label, *on).clicked()
                        {
                            action = Some(*act);
                        }
                        if let Some((label, act)) = &bar.secondary
                            && secondary_button(ui, label, true).clicked()
                        {
                            action = Some(*act);
                        }
                        if let Some(h) = &bar.hint {
                            theme::meta(ui, h);
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.page)
                    .inner_margin(Margin::symmetric(24, 8)),
            )
            .show(ui, |ui| {
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                // A screenshot run only: `MC_SHOT_SCROLL` scrolls a long screen to the part to look at.
                if let Some(y) = self.shot_scroll {
                    area = area.vertical_scroll_offset(y);
                }
                area.show(ui, |ui| {
                    // One column, at most 640 wide, centred; on a narrow window it takes the whole width.
                    let avail = ui.available_width();
                    let w = avail.min(640.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(((avail - w) / 2.0 - ui.spacing().item_spacing.x).max(0.0));
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            self.screen(ui);
                            ui.add_space(24.0);
                        });
                    });
                });
            });
        if self.confirm_stop {
            egui::Window::new(self.t("stop_title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(self.t("stop_body"));
                    ui.horizontal(|ui| {
                        if primary_button(ui, &self.t("btn_keep_going"), true).clicked() {
                            self.confirm_stop = false;
                        }
                        if secondary_button(ui, &self.t("btn_stop"), true).clicked() {
                            self.cancel.store(true, Ordering::Relaxed);
                            self.confirm_stop = false;
                        }
                    });
                });
        }
        // A card or sheet in front takes the key presses: Enter must not press a button behind it.
        let modal = self.changes_ui_open();
        self.changes_windows(ctx);
        // A focused button takes Enter itself; the bar's primary would otherwise fire as well.
        let focused = ctx.memory(|m| m.focused().is_some());
        ctx.input(|i| {
            if modal {
                return;
            }
            if i.key_pressed(egui::Key::Enter)
                && !focused
                && let Some((_, act, true)) = &bar.primary
            {
                action = Some(*act);
            }
            if i.key_pressed(egui::Key::Escape) && bar.back == Some("btn_back") {
                action = Some(Act::Back);
            }
        });
        if let Some(a) = action {
            self.act(a);
        }
        self.show_overlays(ctx);
    }
}

impl App {
    /// Timers: instrument polling, warm-up countdown, the live brightness and white readings.
    fn poll(&mut self, ctx: &egui::Context) {
        let step = self.pos.step.clone();
        if step == "plug_in" {
            let due = self
                .instrument_poll
                .is_none_or(|t| t.elapsed() > Duration::from_secs(3));
            if due && !self.is_busy() {
                self.instrument_poll = Some(Instant::now());
                self.spawn(Request::Instruments);
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if self.room.warmup_started.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if matches!(step.as_str(), "brightness" | "white")
            && self.auto_read
            && self.shot.is_none() // a screenshot run never measures
            && !self.is_busy()
            && self.detected
            && let Some(i) = self.pos.display
            && i < self.displays.len()
        {
            let due = self
                .last_read
                .is_none_or(|t| t.elapsed() > Duration::from_millis(self.pipe.read_pause_ms));
            if due {
                self.displays[i].error = None;
                let unit = self.unit(i);
                self.spawn(Request::Read(unit));
            } else {
                // The next live reading starts by itself when the pause is over. Without this the window only
                // drew again when the mouse moved, so each reading waited for the mouse.
                ctx.request_repaint_after(Duration::from_millis(self.pipe.read_pause_ms.max(100)));
            }
        }
        if self.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        let now = Instant::now();
        let before = self.overlays.len();
        self.overlays.retain(|o| o.until.is_none_or(|u| u > now));
        if self.overlays.len() != before {
            ctx.request_repaint();
        }
    }

    fn shot_step(&mut self, ctx: &egui::Context) {
        let Some((_, frames)) = &mut self.shot else {
            return;
        };
        // Frames are counted once the screens are known, so the picture shows them.
        if self.detected {
            *frames += 1;
            if *frames == 1 {
                for d in &mut self.displays {
                    d.ticked = true;
                }
                self.stage_shot_fill();
            }
        }
        let Some((path, frames)) = &mut self.shot else {
            return;
        };
        if *frames == 25 {
            eprintln!(
                "scale: the monitor's {:?}, drawn at {} pixels per point",
                ctx.native_pixels_per_point(),
                ctx.pixels_per_point()
            );
            let path = path.clone();
            let done = self.shot_done.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = shot::write_png(&path, w as u32, h as u32, &rgba);
                done.store(true, Ordering::Relaxed);
            });
        }
        if self.frames < 6000 && !self.shot_done.load(Ordering::Relaxed) {
            ctx.request_repaint();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn show_overlays(&mut self, ctx: &egui::Context) {
        // Each display has its own scale: a size in pixels becomes points with that display's scale (not the main
        // window's). Positions: macOS gives points already; Windows gives pixels of the whole desktop, which the
        // window system converts to points with the primary display's scale.
        let primary_scale = self
            .displays
            .iter()
            .find(|d| d.d.primary)
            .map_or(1.0, |d| d.d.scale_or_1());
        let white_by_system = self.sync_white_cover();
        for (n, o) in self.overlays.iter().enumerate() {
            let Some(d) = self.displays.get(o.idx) else {
                continue;
            };
            if white_by_system && o.kind == OverlayKind::White {
                continue;
            }
            let id = ViewportId::from_hash_of(("overlay", n, o.idx));
            let s = d.d.scale_or_1();
            let (w, h) = match o.kind {
                OverlayKind::Number => (260.0, 260.0),
                _ => (d.d.width as f32 / s, d.d.height as f32 / s),
            };
            let (x, y) = if cfg!(target_os = "macos") {
                (d.d.x as f32, d.d.y as f32)
            } else {
                (d.d.x as f32 / primary_scale, d.d.y as f32 / primary_scale)
            };
            let builder = ViewportBuilder::default()
                .with_decorations(false)
                .with_taskbar(false)
                .with_position(egui::pos2(x, y))
                .with_inner_size(vec2(w, h));
            let kind = o.kind;
            let num = o.idx + 1;
            let scene = self.comfort.compare.clone();
            let wedge_codes = self
                .signal
                .cfg
                .as_ref()
                .map(|c| c.wedge.codes.clone())
                .unwrap_or_default();
            let chroma = self
                .tv
                .pat
                .as_ref()
                .map(|p| (p.chroma.fg, p.chroma.bg, p.chroma.stripe_px));
            let cover = self.stage_cover_view();
            ctx.show_viewport_immediate(id, builder, move |ui, _| {
                let fill = match kind {
                    OverlayKind::White => egui::Color32::WHITE,
                    OverlayKind::Black | OverlayKind::Surround => egui::Color32::BLACK,
                    OverlayKind::Chroma => egui::Color32::BLACK,
                    // A neutral dark surround for judging the patches, as dark as the colorimeter's own.
                    OverlayKind::Patches(..) => egui::Color32::from_gray(0x10),
                    _ => egui::Color32::from_gray(0x20),
                };
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(fill))
                    .show(ui, |ui| {
                        let r = ui.max_rect();
                        match kind {
                            OverlayKind::Number => {
                                ui.painter().text(
                                    r.center(),
                                    egui::Align2::CENTER_CENTER,
                                    num.to_string(),
                                    egui::FontId::proportional(180.0),
                                    egui::Color32::WHITE,
                                );
                            }
                            OverlayKind::Circle => {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    r.height().min(r.width()) * 0.06,
                                    egui::Stroke::new(2.0, egui::Color32::from_gray(0xe0)),
                                );
                            }
                            OverlayKind::White | OverlayKind::Black => {}
                            OverlayKind::Surround => {
                                if let Some(c) = &cover {
                                    c.paint(ui.painter(), r);
                                }
                            }
                            OverlayKind::Chroma => {
                                if let Some((fg, bg, px)) = chroma {
                                    tvmode::paint_chroma(ui.painter(), r, s, fg, bg, px);
                                }
                            }
                            OverlayKind::Wedge => {
                                extras_screen::paint_wedge(ui.painter(), r, &wedge_codes);
                            }
                            OverlayKind::Scene => {
                                if let Some(c) = &scene {
                                    comfort::paint_scene(ui.painter(), r, c);
                                }
                            }
                            OverlayKind::Spot(ho, vo) => {
                                // The patch is drawn at (ho, vo) of the room left beside it; the ring is about its size.
                                let (ho, vo) = (f32::from(ho) / 1000.0, f32::from(vo) / 1000.0);
                                let side = r.width().min(r.height()) * 0.08;
                                let c = pos2(
                                    r.left() + side + ho * (r.width() - 2.0 * side),
                                    r.top() + side + vo * (r.height() - 2.0 * side),
                                );
                                ui.painter().circle_stroke(
                                    c,
                                    side,
                                    egui::Stroke::new(2.0, egui::Color32::from_gray(0xe0)),
                                );
                            }
                            OverlayKind::Patches(white, grey) => {
                                // Two big patches side by side, white on the left and grey on the right.
                                let h = r.height() * 0.5;
                                let w = r.width() * 0.4;
                                let top = r.center().y - h / 2.0;
                                for (x, c) in
                                    [(r.center().x - w - 4.0, white), (r.center().x + 4.0, grey)]
                                {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(pos2(x, top), vec2(w, h)),
                                        0.0,
                                        egui::Color32::from_rgb(c[0], c[1], c[2]),
                                    );
                                }
                            }
                        }
                    });
            });
        }
    }
}
