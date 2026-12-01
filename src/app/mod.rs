//! The window: the shell every screen shares (step strip, progress, content column, action bar), the session state, and
//! the worker events. The screens themselves are in `screens.rs`; the order they come in is `data/flow.toml`.

mod screens;
mod shot;
pub mod theme;

use crate::{
    analyse::Analysis,
    data::{self, KnownModel, MonitorFile, PanelType, Pipeline, ReferenceKind, Target, Texts},
    display::Display,
    flow::{Flow, FlowContext, Pos},
    jobs::{
        self, DdcInfo, Detected, Emit, Event, GainRules, Goal, Job, Outcome, Reading, Request,
        UndoWhat, Unit,
    },
    paths,
    progress::Progress,
    report::{Assessment, Change, DisplayResult},
    results::{self, RunDir},
    sys,
};
use anyhow::Result;
use eframe::egui::{
    self, Align, Layout, Margin, RichText, Vec2, ViewportBuilder, ViewportId, vec2,
};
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
use theme::{primary_button, secondary_button, text_button};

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
}

pub struct DState {
    pub d: Display,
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
}

impl DState {
    fn new(d: Display) -> DState {
        DState {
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
        }
    }
}

/// The trusted screen of the "match" and "best" goals.
#[derive(Default)]
pub struct Reference {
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Next,
    Back,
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
}

#[derive(Default)]
pub struct Bar {
    pub back: Option<&'static str>,
    pub secondary: Option<(String, Act)>,
    pub primary: Option<(String, Act, bool)>,
    pub hint: Option<String>,
}

pub struct RecoverItem {
    pub dir: PathBuf,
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
    pub confirm_stop: bool,
    pub note: Option<String>,
    pub recover: Option<Vec<RecoverItem>>,
    pub loader_admin_needed: bool,
    pub hdr_turned_off: Vec<usize>,

    pub session_dir: PathBuf,
    pub report_path: Option<PathBuf>,
    pub undo_open: bool,
    pub more_open: bool,
    pub where_open: bool,

    tx: Sender<Event>,
    rx: Receiver<Event>,
    ctx: egui::Context,
    _awake: sys::Awake,
    frames: u32,
    shot: Option<(PathBuf, u32)>,
    shot_done: Arc<AtomicBool>,
    dark_override: bool,
}

pub struct Options {
    /// Jump to this step and save a PNG of the window to the path, then quit (checks a screen without clicking).
    pub shot: Option<(String, PathBuf)>,
    pub size: Option<[f32; 2]>,
}

/// Open the window.
pub fn run(opts: Options) -> Result<()> {
    let size = opts.size.unwrap_or([1000.0, 720.0]);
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
        let (monitors, data_warnings) = monitors.unwrap_or_default();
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
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M").to_string();
        let computer = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_default();
        let session_dir =
            paths::results_dir().join(results::safe_name(&format!("session-{stamp}-{computer}")));
        let pending = crate::undo::pending();
        let recover = (!pending.is_empty()).then(|| {
            pending
                .into_iter()
                .map(|dir| RecoverItem {
                    name: results::load_backup(&dir.join("backup.json"))
                        .map(|b| b.display_name)
                        .unwrap_or_default(),
                    dir,
                    result: None,
                })
                .collect()
        });
        let shot = opts.shot.as_ref().map(|(_, p)| (p.clone(), 0));
        let mut app = App {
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
            load_error,
            data_warnings,
            ccss_warnings: vec![],
            closing: false,
            pos: Pos::new("welcome", None),
            displays: vec![],
            instruments: vec![],
            instrument_poll: None,
            instrument_since: Instant::now(),
            argyll_error: None,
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
            confirm_stop: false,
            note: None,
            recover,
            loader_admin_needed: false,
            hdr_turned_off: vec![],
            session_dir,
            report_path: None,
            undo_open: false,
            more_open: false,
            where_open: false,
            tx,
            rx,
            ctx: ctx.clone(),
            _awake: sys::Awake::new(),
            frames: 0,
            shot,
            shot_done: Arc::new(AtomicBool::new(false)),
            dark_override: false,
        };
        theme::apply(ctx);
        app.spawn(Request::Detect);
        if let Some((step, _)) = opts.shot {
            let per = app
                .flow
                .steps()
                .iter()
                .any(|s| s.id == step && s.per_display);
            app.pos = Pos::new(&step, per.then_some(0));
            app.goal = Some("accurate".into());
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
        // Without the real pipeline settings (refinement rounds and the like) nothing measures or changes a screen.
        if !self.pipe_ok
            && !matches!(
                job,
                Job::Detect | Job::Instruments | Job::Undo | Job::EnableLoader
            )
        {
            self.note = Some(self.t("pipeline_unreadable"));
            return;
        }
        let polls = matches!(job, Job::Instruments);
        if !polls {
            self.busy = Some(job);
            self.busy_idx = req.idx();
            self.progress = None;
            self.cancel = Arc::new(AtomicBool::new(false));
            // Nothing of ours may sit over the colorimeter's patch; only the white surround of the dimming test stays.
            self.overlays.retain(|o| o.kind == OverlayKind::White);
        }
        jobs::spawn(req, self.cancel.clone(), self.emit());
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    // ---- units and goals --------------------------------------------------------------------------------------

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

    pub fn name_of(&self, idx: usize) -> String {
        self.displays
            .get(idx)
            .map(|d| d.d.name.clone())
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
            // Never empty: a screen with no folder of its own (a trusted screen that is not calibrated) works in the
            // session folder, not in whatever folder the program was started from.
            run_dir: d
                .run_dir
                .clone()
                .unwrap_or_else(|| self.session_dir.join(format!("screen-{}", idx + 1))),
            allowed: self.monitor_of(idx).and_then(|m| m.ddc_allowed.clone()),
            caps: d.ddc.as_ref().and_then(|i| i.caps.clone()),
            gains: GainRules {
                nominal: self.monitor_of(idx).and_then(|m| m.gain_nominal),
                need_preset: self.monitor_of(idx).and_then(|m| m.gains_need_preset),
            },
        }
    }

    /// Make the results folder of every ticked screen that has none yet, before anything measures or changes it.
    /// A folder that cannot be made is shown, and that screen's jobs are not started.
    fn ensure_run_dirs(&mut self) {
        let root = paths::results_dir();
        for i in 0..self.displays.len() {
            let d = &mut self.displays[i];
            if !d.ticked || d.run_dir.is_some() {
                continue;
            }
            match RunDir::create(&root, &d.d.monitor_id()) {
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
    pub fn goal_for(&self, _idx: usize) -> Goal {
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

    pub fn target_words(&self, idx: usize) -> String {
        let g = self.goal_for(idx);
        let name = if self.goal.as_deref() == Some("accurate") {
            self.target().map_or_else(String::new, |t| t.title.clone())
        } else {
            self.t("target_matched")
        };
        format!(
            "{name}: white {:.4},{:.4}, gamma {:.2}, {}",
            g.white_xy[0],
            g.white_xy[1],
            g.gamma(),
            g.nits
                .map_or("the screen's own brightness".to_string(), |n| format!(
                    "{n:.0} cd/m2"
                ))
        )
    }

    // ---- flow ---------------------------------------------------------------------------------------------------

    pub fn go(&mut self, pos: Pos) {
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
            "dimming_check" if self.displays[idx].dimming == Dimming::Idle => {
                self.start_dimming(idx);
            }
            "measure" if self.displays[idx].profile.is_none() && !self.is_busy() => {
                let goal = self.goal_for(idx);
                let unit = self.unit(idx);
                let pipe = self.pipe.clone();
                self.spawn(Request::Calibrate { unit, goal, pipe });
            }
            "verify" if self.displays[idx].after.is_none() && !self.is_busy() => {
                let d = &self.displays[idx];
                if let (Some(profile), Some(cal)) = (d.profile.clone(), d.cal.clone()) {
                    let unit = self.unit(idx);
                    self.spawn(Request::Verify { unit, profile, cal });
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
        if let Some(p) = self.flow.prev(&*self, &self.pos) {
            self.go(p);
        }
    }

    /// Move to the first step of a screen's own steps that comes after `after`.
    fn step_count(&self) -> (usize, usize) {
        self.flow.index_of(self, &self.pos)
    }

    pub fn ref_connected(&self) -> Option<usize> {
        if self.goal.as_deref() == Some("accurate") {
            return None;
        }
        self.reference.idx
    }

    // ---- events -------------------------------------------------------------------------------------------------

    fn on_event(&mut self, e: Event) {
        match e {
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
                if let Some(d) = self.displays.get_mut(idx) {
                    d.trail.push(reading.uv);
                    if d.trail.len() > 6 {
                        d.trail.remove(0);
                    }
                    d.live = Some(reading);
                }
            }
            Event::Done { job, idx, result } => self.on_done(job, idx, result),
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
                    Job::DimmingBlack | Job::DimmingWhite => {
                        self.displays[idx].dimming = Dimming::Idle;
                        self.fail(idx, e);
                    }
                    Job::Read => {
                        self.auto_read = false;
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
            }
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
            } => {
                let d = &mut self.displays[idx];
                if let Some(r) = reading {
                    d.live = Some(r);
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
                let d = &mut self.displays[idx];
                d.after = Some(*analysis);
                d.installed = installed;
                d.loader_off = loader_off;
                self.loader_admin_needed |= loader_off;
                if !installed {
                    d.notes.push(self.texts.get("note_not_installed"));
                }
                sys::chime();
                self.next();
            }
            Outcome::Undone(lines) => {
                if let Some(d) = self.displays.get_mut(idx) {
                    d.undone.extend(lines);
                    d.error = None;
                }
            }
            Outcome::Loader(state) => {
                for d in &mut self.displays {
                    d.loader_off = state == Some(false);
                }
                self.loader_admin_needed = state == Some(false);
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
            QuickFor::Limits => self.displays[idx].before = Some(a),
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
            let known = self
                .known
                .iter()
                .find(|k| d.d.name.to_lowercase().contains(&k.model.to_lowercase()));
            let (s, why) = crate::matching::score(a, known);
            rows.push((i, s, why));
        }
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        self.best = rows;
    }

    // ---- bar ----------------------------------------------------------------------------------------------------

    fn long_job_running(&self) -> bool {
        self.busy
            .is_some_and(|j| !matches!(j, Job::Detect | Job::Instruments | Job::Setup | Job::Undo))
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
            "welcome" => {
                b.primary = Some((
                    self.t("btn_start"),
                    Act::Next,
                    self.detected
                        && self.load_error.is_none()
                        && self.argyll_error.is_none()
                        && !paths::translocated(),
                ));
                if self.latest_report().is_some() {
                    b.secondary = Some((self.t("btn_open_past_report"), Act::OpenReport));
                }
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
                let ok = self.reference.kind.is_some()
                    && (self.reference.idx.is_some() || self.reference.unconnected);
                b.primary = Some((self.t("btn_continue"), Act::Next, ok));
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
            "ref_limits" => b.primary = Some((self.t("btn_match_possible"), Act::Next, !busy)),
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
                b.primary = Some((self.t("btn_quit"), Act::Quit, true));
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
            Act::Back => self.back(),
            Act::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Act::Stop => self.confirm_stop = true,
            Act::OpenReport => {
                if let Some(p) = self.latest_report() {
                    let _ = sys::open_path(&p);
                }
            }
            Act::InPlace => {
                if let Some(i) = idx {
                    self.quick_for = QuickFor::Hang;
                    let unit = self.unit(i);
                    let pipe = self.pipe.clone();
                    self.displays[i].error = None;
                    self.spawn(Request::Quick(unit, pipe));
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
                    let mut unit = Unit {
                        idx: 0,
                        display: Display::default(),
                        argyll_no: 1,
                        instrument: self.instruments.first().map_or(1, |x| x.0),
                        ccss: self
                            .reference
                            .kind
                            .and_then(|k| self.kinds.get(k))
                            .and_then(|k| data::ccss_for_tech(&k.tech, &self.panels)),
                        run_dir: self.session_dir.clone(),
                        allowed: None,
                        caps: None,
                        gains: GainRules::default(),
                    };
                    unit.idx = 0;
                    self.spawn(Request::Spot(unit));
                } else {
                    let mut unit = self.unit(i);
                    if let Some(k) = self.reference.kind.and_then(|k| self.kinds.get(k)) {
                        unit.ccss = data::ccss_for_tech(&k.tech, &self.panels).or(unit.ccss);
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
                    d.installed = false;
                    d.error = None;
                    d.finished = false;
                    d.rounds += 1;
                    self.go(Pos::new("measure", Some(i)));
                }
            }
            Act::FinishScreen => {
                if let Some(i) = idx {
                    self.displays[i].finished = true;
                    if let Some(dir) = self.displays[i].run_dir.clone() {
                        let _ = crate::undo::mark_finished(&dir);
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
        let mut best: Option<PathBuf> = None;
        for e in std::fs::read_dir(paths::results_dir()).ok()?.flatten() {
            let p = e.path().join("report.html");
            if p.is_file() && best.as_ref().is_none_or(|b| &p > b) {
                best = Some(p);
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
        let displays: Vec<DisplayResult> = self
            .displays
            .iter()
            .enumerate()
            .filter(|(_, d)| d.ticked && d.setup_done)
            .map(|(i, d)| DisplayResult {
                name: d.d.name.clone(),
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
                drift: None,
                goal_xy: (self.goal.as_deref() != Some("accurate")
                    && self.ref_connected() != Some(i))
                .then(|| self.goal_for(i).white_xy),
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
    }

    pub fn start_undo(&mut self, idx: usize, what: UndoWhat) {
        let unit = self.unit(idx);
        self.spawn(Request::Undo { unit, what });
    }

    pub fn do_recover(&mut self) {
        let displays = crate::display::list().unwrap_or_default();
        let argyll = crate::argyll::list_displays().unwrap_or_default();
        let monitors = &self.monitors;
        let Some(items) = &mut self.recover else {
            return;
        };
        for it in items.iter_mut().filter(|i| i.result.is_none()) {
            let backup = results::load_backup(&it.dir.join("backup.json")).ok();
            let disp = backup
                .as_ref()
                .and_then(|b| crate::display::find_saved(&displays, &b.monitor_id, &b.instance));
            let no = disp.and_then(|d| crate::argyll::match_display(&argyll, d));
            // The monitor's own data file narrows which settings may be written back, as in a normal undo.
            let allowed = disp
                .and_then(|d| data::monitor_for(monitors, d))
                .and_then(|m| m.ddc_allowed.clone());
            // A run that finished and installed its profile only has the loader left to look at.
            let what = if crate::undo::is_complete(&it.dir) {
                UndoWhat::Loader
            } else {
                UndoWhat::Both
            };
            let r = jobs::undo_run(&it.dir, disp, no, what, allowed.as_deref())
                .map_err(|e| format!("{e:#}"))
                .and_then(jobs::UndoReport::into_result);
            if r.is_ok() {
                let _ = crate::undo::mark_finished(&it.dir);
            }
            it.result = Some(r);
        }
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
            _ => true,
        }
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
        // The window goes dark while measuring so the program does not light the room.
        let measuring =
            self.long_job_running() && matches!(self.pos.step.as_str(), "measure" | "verify");
        if measuring != self.dark_override {
            self.dark_override = measuring;
            ctx.set_theme(if measuring {
                egui::ThemePreference::Dark
            } else {
                egui::ThemePreference::System
            });
        }
        self.poll(ctx);
        self.shot_step(ctx);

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
            return;
        }
        let (n, total) = self.step_count();
        egui::Panel::top("strip")
            .exact_size(56.0)
            .frame(
                egui::Frame::new()
                    .fill(p.page)
                    .inner_margin(Margin::symmetric(24, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let name = self.t(&format!("{}_step", self.pos.step));
                    ui.label(
                        RichText::new(self.tf(
                            "strip_step",
                            &[
                                ("n", n.to_string()),
                                ("total", total.to_string()),
                                ("name", name),
                            ],
                        ))
                        .size(16.0),
                    );
                    if let Some(i) = self.pos.display
                        && self.displays.len() > 1
                        && let Some(d) = self.displays.get(i)
                    {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{}  ({})", d.d.name, i + 1))
                                    .size(16.0)
                                    .color(p.text2),
                            );
                        });
                    }
                });
            });
        egui::Panel::top("progress")
            .exact_size(6.0)
            .frame(egui::Frame::new().fill(p.page))
            .show(ui, |ui| {
                theme::progress_bar(ui, "step_progress", n as f32 / total.max(1) as f32);
            });
        let bar = self.bar();
        let mut action: Option<Act> = None;
        egui::Panel::bottom("actions")
            .exact_size(72.0)
            .frame(
                egui::Frame::new()
                    .fill(p.page)
                    .inner_margin(Margin::symmetric(24, 12)),
            )
            .show(ui, |ui| {
                theme::hairline(ui);
                ui.add_space(4.0);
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
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // One column, at most 640 wide, centred; on a narrow window it takes the whole width.
                        let avail = ui.available_width();
                        let w = avail.min(640.0);
                        ui.horizontal_top(|ui| {
                            ui.add_space(
                                ((avail - w) / 2.0 - ui.spacing().item_spacing.x).max(0.0),
                            );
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
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Enter)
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
        let Some((path, frames)) = &mut self.shot else {
            return;
        };
        // Frames are counted once the screens are known, so the picture shows them.
        if self.detected {
            *frames += 1;
            if *frames == 1 {
                for d in &mut self.displays {
                    d.ticked = true;
                }
            }
        }
        if *frames == 25 {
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
        for (n, o) in self.overlays.iter().enumerate() {
            let Some(d) = self.displays.get(o.idx) else {
                continue;
            };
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
            ctx.show_viewport_immediate(id, builder, move |ui, _| {
                let fill = if kind == OverlayKind::White {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::from_gray(0x20)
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
                            OverlayKind::White => {}
                        }
                    });
            });
        }
    }
}
