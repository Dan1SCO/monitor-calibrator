//! What the screens show during a reading: the measured screen covered by its surround with the line-up box or the
//! patch, the window's measuring mode on another screen, plain black on the rest. Everything static is neutral dim
//! grey and creeps a few pixels on self-emissive panels; nothing grows or flashes.

use super::{App, Overlay, OverlayKind};
use crate::{
    cover_window::{self, Scene},
    display::Display,
    jobs::{Place, Request},
    measuring::{self, Surround},
    stage_os,
};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Stroke, ViewportCommand, pos2, vec2,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Where a measuring run is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// The box is shown; readings until the meter sits on it.
    LineUp,
    /// The meter is on the box: the run starts by itself at this moment.
    Countdown(Instant),
    /// The tools are measuring.
    Running,
}

/// A measuring run's screens: the measured one covered, the window in measuring mode on another (or covering the
/// measured one when there is only one), black on the rest. Opened by a press on Calibrate or Check, put back at the
/// end, at Stop and when the window closes.
pub struct Stage {
    pub idx: usize,
    pub surround: Surround,
    pub started: Instant,
    pub phase: Phase,
    pub place: Place,
    /// The screen the window moved to; None with one screen.
    pub page_on: Option<usize>,
    /// The job that runs once the meter is on the box.
    pub pending: Option<Request>,
    /// Box readings during line-up.
    pub reads: Vec<f64>,
    pub last_error: Option<String>,
    /// The window's place before measuring mode, to put it back.
    pub window_was: Option<egui::Rect>,
    pub os: stage_os::StageFile,
    pub run_dir: std::path::PathBuf,
    /// When the job started, and how long it is expected to take.
    pub running_since: Option<Instant>,
    pub expected_s: f64,
    /// The covers drawn by the system (Windows), by screen; empty where the window draws them itself.
    pub covers: Vec<(usize, cover_window::Cover)>,
    /// The run being made, to start it again after something came over the patch.
    pub kind: RunKind,
    pub retakes: u32,
    /// Something else came to the front or over the patch: the run is stopped and taken again.
    pub disturbed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Calibrate,
    Verify,
}

impl RunKind {
    fn of(req: &Request) -> RunKind {
        if matches!(req, Request::Calibrate { .. }) {
            RunKind::Calibrate
        } else {
            RunKind::Verify
        }
    }
}

/// The per-screen steps that read the colorimeter outside a measuring run: the other screens are darkened in them.
pub const READING_STEPS: [&str; 6] = [
    "hang",
    "meter_check",
    "dimming_check",
    "brightness",
    "white",
    "quick_check",
];

/// Quiet grey words on black: 5.3:1, readable while the person places the meter.
const QUIET_TEXT: f32 = 0.5;

/// Main grey words on black: 7.4:1, still dim beside the measured screen.
const MAIN_TEXT: f32 = 0.6;

/// A run is taken again this many times after something came over the patch, then it stops with the reason.
const MAX_RETAKES: u32 = 2;

/// The line-up box's side in points when the screen or the measuring rules are unknown.
const FALLBACK_BOX_POINTS: f32 = 40.0;

impl Stage {
    pub fn elapsed_s(&self) -> u64 {
        self.started.elapsed().as_secs()
    }
}

/// The black floor a box reading is compared with during line-up: the meter off the screen reads about nothing.
const LINEUP_BLACK: f64 = 0.05;

/// The words for the measuring page and the one-screen surround.
#[derive(Default)]
struct StageWords {
    title: String,
    what: String,
    left: String,
    fraction: f32,
}

/// What a window-drawn cover of the measured screen shows: the surround and, during line-up, the box with its line.
pub struct CoverView {
    surround: Surround,
    lineup: bool,
    /// The box's side in points.
    side: f32,
    words: String,
    shift: egui::Vec2,
}

impl CoverView {
    pub fn paint(&self, painter: &egui::Painter, rect: Rect) {
        painter.rect_filled(rect, 0.0, grey(self.surround.level));
        if self.lineup {
            paint_lineup(
                painter,
                rect.center(),
                self.side,
                &self.words,
                &self.surround,
                self.shift,
            );
        }
    }
}

impl App {
    /// The calibration request for a screen.
    pub(super) fn calibrate_request(&self, idx: usize) -> Request {
        Request::Calibrate {
            unit: self.unit(idx),
            goal: self.goal_for(idx),
            pipe: self.pipe.clone(),
        }
    }

    /// The check request for a screen; None until it has a profile and a calibration.
    pub(super) fn verify_request(&self, idx: usize) -> Option<Request> {
        let d = &self.displays[idx];
        let (Some(profile), Some(cal)) = (d.profile.clone(), d.cal.clone()) else {
            return None;
        };
        Some(Request::Verify {
            unit: self.unit(idx),
            profile,
            cal,
        })
    }

    /// Start measuring a screen: open the stage and line up the meter; `req` runs once it is on the box. A screenshot
    /// run draws the stage and starts nothing.
    pub(super) fn stage_begin(&mut self, idx: usize, req: Request) {
        let kind = RunKind::of(&req);
        // The next run on the same screen (the check after the calibration): the meter has not moved, so it starts
        // after the countdown with no new line-up.
        if let Some(s) = self.stage.as_mut().filter(|s| s.idx == idx) {
            if let Ok(cfg) = measuring::config() {
                s.expected_s = expected_s(cfg, kind);
            }
            s.kind = kind;
            s.retakes = 0;
            s.pending = Some(req);
            s.phase = Phase::Countdown(Instant::now());
            return;
        }
        self.stage_end();
        let Ok(cfg) = measuring::config() else {
            // Without the measuring rules the run goes as before: Argyll's own black surround and the centre.
            self.spawn(req);
            return;
        };
        let tech = self.tech_of(idx).unwrap_or_default();
        let surround = cfg.surround(&tech, false);
        let page_on = self.window_screen(idx);
        let mut stage = Stage {
            idx,
            surround,
            started: Instant::now(),
            phase: Phase::LineUp,
            place: Place {
                surround: surround.level > 0.0,
                ..Place::default()
            },
            page_on,
            pending: Some(req),
            reads: Vec::new(),
            last_error: None,
            window_was: None,
            os: stage_os::StageFile::default(),
            run_dir: self.unit(idx).run_dir,
            running_since: None,
            expected_s: expected_s(cfg, kind),
            covers: Vec::new(),
            kind,
            retakes: 0,
            disturbed: false,
        };
        if self.shot.is_none() {
            self.stage_open_os(&mut stage);
            self.open_covers(&mut stage);
        }
        self.overlays.clear();
        // Where the system could not draw the covers, the window draws them as its own extra windows.
        if page_on.is_some() && stage.covers.is_empty() {
            self.overlays.push(Overlay {
                idx,
                kind: OverlayKind::Surround,
                until: None,
            });
            for i in 0..self.displays.len() {
                if i != idx && Some(i) != page_on {
                    self.overlays.push(Overlay {
                        idx: i,
                        kind: OverlayKind::Black,
                        until: None,
                    });
                }
            }
        }
        self.stage = Some(stage);
    }

    /// With more than one screen, the program's window never stays on the screen being worked on: the hanging
    /// circle, the colour tool's black fill and the patches would cover it, and the person could not see the number
    /// or reach the buttons. It goes to another screen (the main one when that is free) and stays there.
    pub(super) fn window_off_measured(&mut self, idx: usize) {
        if self.shot.is_some() || self.stage.is_some() || self.displays.len() < 2 {
            return;
        }
        let Some(measured) = self.displays.get(idx) else {
            return;
        };
        let other = self
            .window_screen(idx)
            .and_then(|i| self.displays.get(i))
            .map(|d| desktop_rect(&d.d));
        if let Some(to) = other
            && stage_os::own_window_off(crate::PRODUCT_NAME, Some(desktop_rect(&measured.d)), to)
        {
            self.ctx.request_repaint();
        }
    }

    /// The screen the window is on while screen `idx` is worked on: the one it really is on now when that is not
    /// `idx` (asked of the system, so a cover is never put over the window), else the main screen when that is free,
    /// else the first other one. None with one screen.
    pub(super) fn window_screen(&self, idx: usize) -> Option<usize> {
        if let Some((x, y)) = stage_os::own_window_centre(crate::PRODUCT_NAME)
            && let Some(i) = self.displays.iter().position(|d| {
                let r = desktop_rect(&d.d);
                x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
            })
            && i != idx
        {
            return Some(i);
        }
        self.displays
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != idx)
            .max_by_key(|(i, d)| (d.d.primary, std::cmp::Reverse(*i)))
            .map(|(i, _)| i)
    }

    /// While a step reads the colorimeter on screen `idx`: the window fills its own screen (it is dark in these
    /// steps) and every further screen is covered in black, so no other screen lights the room or the meter. The
    /// covers go when the step is left (`App::go`).
    pub(super) fn darken_others(&mut self, idx: usize) {
        self.dark_covers.clear();
        if self.shot.is_some() || self.stage.is_some() || self.displays.len() < 2 {
            return;
        }
        let window = self.window_screen(idx);
        self.ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        for (i, d) in self.displays.iter().enumerate() {
            if i == idx || Some(i) == window {
                continue;
            }
            if let Ok(c) = cover_window::Cover::open(screen_area(&d.d), Scene::default()) {
                self.dark_covers.push(c);
            }
        }
        // The hang step shows where the meter goes first; its cover comes when the reading starts.
        if self.pos.step != "hang" {
            self.cover_measured(idx);
        }
    }

    /// Black over the screen being read, above the taskbar and anything else on it, with a hole in the middle
    /// where the colour tool draws its patch. Goes with the other covers when the step is left.
    pub(super) fn cover_measured(&mut self, idx: usize) {
        if self.shot.is_some() || self.stage.is_some() {
            return;
        }
        let (Some(d), Ok(cfg)) = (self.displays.get(idx), measuring::config()) else {
            return;
        };
        let d = &d.d;
        let patch = cfg.patch_px(d.height, crate::argyll::PATCH_CENTRE.2);
        let half = (cfg.keep_out_px(patch, d.width, edid_width_cm(d)) / 2.0) as i32;
        let (cx, cy) = (d.width as i32 / 2, d.height as i32 / 2);
        let scene = Scene {
            hole: Some([cx - half, cy - half, cx + half, cy + half]),
            ..Scene::default()
        };
        if let Ok(c) = cover_window::Cover::open(screen_area(d), scene) {
            self.dark_covers.push(c);
        }
    }

    /// The computer-side changes: the window to its measuring screen, other programs' windows off the measured one,
    /// the pointer kept on the measuring screen. Each is put back by [`App::stage_end`].
    fn stage_open_os(&mut self, stage: &mut Stage) {
        let Some(page) = stage.page_on else {
            return;
        };
        let (Some(measured), Some(page_d)) =
            (self.displays.get(stage.idx), self.displays.get(page))
        else {
            return;
        };
        let (from, to) = (desktop_rect(&measured.d), desktop_rect(&page_d.d));
        stage.window_was = self.ctx.input(|i| i.viewport().outer_rect);
        let skip = measuring::config().map_or(&[][..], |c| c.lock.other_tools.as_slice());
        if let Err(e) = stage_os::move_windows(&stage.run_dir, from, to, skip, &mut stage.os) {
            stage.last_error = Some(e.to_string());
        }
        stage.os.clip = Some(to);
        let _ = stage.os.save(&stage.run_dir);
        stage_os::confine_pointer(to);
        // The window goes to the measuring screen (moved by the system itself, in desktop pixels: a maximised
        // window ignores a position sent through the window library) and fills it.
        stage_os::own_window_off(crate::PRODUCT_NAME, None, to);
        // Maximised without a frame rather than full screen: a full-screen drawn window is what graphics drivers' game
        // overlays announce themselves on.
        self.ctx
            .send_viewport_cmd(ViewportCommand::Decorations(false));
        self.ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
    }

    /// The system-drawn covers: the measured screen's surround and black on every screen but the window's.
    fn open_covers(&self, stage: &mut Stage) {
        for (i, d) in self.displays.iter().enumerate() {
            if Some(i) == stage.page_on {
                continue;
            }
            let scene = if i == stage.idx {
                self.cover_scene(stage)
            } else {
                Scene::default()
            };
            match cover_window::Cover::open(screen_area(&d.d), scene) {
                Ok(c) => stage.covers.push((i, c)),
                Err(_) => {
                    stage.covers.clear();
                    return;
                }
            }
        }
        // With one screen the cover is the measuring screen; the window steps aside until the end.
        if stage.page_on.is_none() && !stage.covers.is_empty() {
            self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }

    /// What the measured screen's cover shows now, in its own pixels.
    fn cover_scene(&self, s: &Stage) -> Scene {
        let Ok(cfg) = measuring::config() else {
            return Scene::default();
        };
        let Some(d) = self.displays.get(s.idx) else {
            return Scene::default();
        };
        let d = &d.d;
        let (w, h) = (d.width as i32, d.height as i32);
        let cm = edid_width_cm(d);
        let shift = creep(&s.surround, s.elapsed_s());
        let (dx, dy) = (shift.x as i32, shift.y as i32);
        let cx = (s.place.patch.0 * f64::from(w)) as i32;
        let cy = (s.place.patch.1 * f64::from(h)) as i32;
        let mut scene = Scene {
            grey: grey_byte(s.surround.level),
            ..Scene::default()
        };
        let StageWords { what, left, .. } = self.stage_words();
        if s.phase == Phase::Running {
            let patch = cfg.patch_px(d.height, s.place.patch.2);
            let half = (cfg.keep_out_px(patch, d.width, cm) / 2.0) as i32;
            scene.hole = Some([cx - half, cy - half, cx + half, cy + half]);
        } else {
            let half = (cfg.box_px(d.width, cm) / 2.0) as i32;
            scene.lit_box = Some(([cx - half, cy - half, cx + half, cy + half], 255));
            scene.line = Some((what, cx + dx, cy + half * 2 + dy, grey_byte(QUIET_TEXT)));
        }
        if s.page_on.is_none() {
            // One screen: the track at the bottom edge, far from the meter, with the time left above it.
            let f = self
                .progress
                .as_ref()
                .map_or(0.0, |p| p.fraction)
                .clamp(0.0, 1.0);
            let (l, r) = (24 + dx, w - 24 + dx);
            let (t, b) = (h - 18 + dy, h - 15 + dy);
            let mw = ((r - l) as f32 * 0.06).max(4.0) as i32;
            let ml = l + ((r - l - mw) as f32 * f) as i32;
            scene.track = Some((
                [l, t, r, b],
                grey_byte(s.surround.static_level * 0.6),
                ml,
                ml + mw,
                grey_byte(s.surround.static_level),
            ));
            if s.phase == Phase::Running && !left.is_empty() {
                scene.line = Some((left, w / 2 + dx, t - 28, grey_byte(s.surround.static_level)));
            }
        }
        scene
    }

    /// Something other than the colour tool came over the patch or to the front during a reading.
    fn disturbed_now(&self, s: &Stage) -> bool {
        let Some(d) = self.displays.get(s.idx) else {
            return false;
        };
        // Only once the tool is drawing patches.
        if self.progress.as_ref().is_none_or(|p| p.readings == 0) {
            return false;
        }
        let x = d.d.x + (s.place.patch.0 * f64::from(d.d.width)) as i32;
        let y = d.d.y + (s.place.patch.1 * f64::from(d.d.height)) as i32;
        let Some((front, at)) = stage_os::front_and_at(x, y, desktop_rect(&d.d)) else {
            return false;
        };
        let front_ok = matches!(
            front.as_str(),
            "" | "self" | "dispcal" | "dispread" | "explorer"
        );
        !front_ok || !matches!(at.as_str(), "dispcal" | "dispread" | "")
    }

    /// Put everything back: the window, other programs' windows, the pointer, the covers.
    pub(super) fn stage_end(&mut self) {
        let Some(stage) = self.stage.take() else {
            return;
        };
        self.overlays
            .retain(|o| !matches!(o.kind, OverlayKind::Surround | OverlayKind::Black));
        if self.shot.is_some() {
            return;
        }
        drop(stage.covers);
        stage_os::put_back(&stage.os);
        stage_os::StageFile::finish(&stage.run_dir);
        if stage.page_on.is_none() {
            self.ctx
                .send_viewport_cmd(ViewportCommand::Minimized(false));
        } else {
            self.ctx
                .send_viewport_cmd(ViewportCommand::Maximized(false));
            self.ctx
                .send_viewport_cmd(ViewportCommand::Decorations(true));
            if let Some(r) = stage.window_was {
                self.ctx
                    .send_viewport_cmd(ViewportCommand::OuterPosition(r.min));
                self.ctx
                    .send_viewport_cmd(ViewportCommand::InnerSize(r.size()));
            }
        }
    }

    /// One step of the stage, every frame: line-up readings, the countdown, then the job.
    pub(super) fn stage_tick(&mut self) {
        let Ok(cfg) = measuring::config() else {
            return;
        };
        let Some(stage) = &self.stage else {
            return;
        };
        if self.shot.is_some() {
            return;
        }
        if stage.covers.iter().any(|(_, c)| c.clicked()) {
            self.stage_stop();
            return;
        }
        let disturbed = stage.phase == Phase::Running
            && self.busy.is_some()
            && !stage.disturbed
            && self.disturbed_now(stage);
        let Some(stage) = &mut self.stage else {
            return;
        };
        // Something came over the patch or to the front: stop this run and take it again.
        if disturbed {
            stage.disturbed = true;
            self.cancel.store(true, Ordering::Relaxed);
        }
        match stage.phase {
            Phase::LineUp => {
                if cfg.on_target(&stage.reads, LINEUP_BLACK) {
                    stage.phase = Phase::Countdown(Instant::now());
                } else if self.busy.is_none() {
                    let idx = stage.idx;
                    let unit = self.unit(idx);
                    self.spawn(Request::Read(unit));
                }
            }
            Phase::Countdown(at) => {
                if at.elapsed().as_secs() >= cfg.lineup.countdown_s && self.busy.is_none() {
                    stage.phase = Phase::Running;
                    stage.running_since = Some(Instant::now());
                    if let Some(mut req) = stage.pending.take() {
                        req.set_place(stage.place);
                        self.spawn(req);
                    }
                }
            }
            // A run that ended with nothing after it (stopped, or a step that does not measure next): put back.
            Phase::Running => {
                if self.busy.is_none()
                    && stage.pending.is_none()
                    && stage
                        .running_since
                        .is_some_and(|t| t.elapsed().as_secs() > 3)
                {
                    self.stage_end();
                    return;
                }
            }
        }
        if let Some(s) = &self.stage
            && let Some((_, c)) = s.covers.iter().find(|(i, _)| *i == s.idx)
        {
            c.set(self.cover_scene(s));
        }
        self.ctx.request_repaint_after(Duration::from_millis(250));
    }

    /// A run ended in an error: when it was stopped because something came over the patch, take it again (up to
    /// [`MAX_RETAKES`]); true when it is being taken again.
    pub(super) fn stage_retake(&mut self) -> bool {
        let Some(s) = self.stage.as_mut().filter(|s| s.disturbed) else {
            return false;
        };
        s.disturbed = false;
        if s.retakes >= MAX_RETAKES {
            return false;
        }
        s.retakes += 1;
        let (idx, kind) = (s.idx, s.kind);
        let req = match kind {
            RunKind::Calibrate => {
                self.displays[idx].profile = None;
                self.calibrate_request(idx)
            }
            RunKind::Verify => match self.verify_request(idx) {
                Some(req) => req,
                None => return false,
            },
        };
        self.cancel = Arc::new(AtomicBool::new(false));
        let line = self.t("meas_retake");
        if let Some(s) = self.stage.as_mut() {
            s.pending = Some(req);
            s.phase = Phase::Countdown(Instant::now());
            s.last_error = Some(line);
        }
        true
    }

    /// A box reading during line-up; true when the stage took it.
    pub(super) fn stage_reading(&mut self, nits: f64) -> bool {
        match &mut self.stage {
            Some(s) if s.phase == Phase::LineUp => {
                s.reads.push(nits);
                if s.reads.len() > 8 {
                    s.reads.remove(0);
                }
                true
            }
            _ => false,
        }
    }

    /// A line-up reading failed: shown on the measuring page, and the readings carry on.
    pub(super) fn stage_read_failed(&mut self, why: String) -> bool {
        match &mut self.stage {
            Some(s) if s.phase == Phase::LineUp => {
                s.last_error = Some(why);
                true
            }
            _ => false,
        }
    }

    /// Stop from the measuring page or Escape: the job is stopped and everything is put back.
    pub(super) fn stage_stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if self.busy.is_none() {
            self.stage_end();
        }
    }

    /// The place readings go to for a screen: the stage's while one is open for it.
    pub(super) fn place_of(&self, idx: usize) -> Place {
        self.stage
            .as_ref()
            .filter(|s| s.idx == idx)
            .map(|s| s.place)
            .unwrap_or_default()
    }

    fn stage_words(&self) -> StageWords {
        let Some(s) = &self.stage else {
            return StageWords::default();
        };
        let (what, fraction) = match s.phase {
            Phase::LineUp => (self.t("meas_lineup"), 0.0),
            Phase::Countdown(_) => (self.t("meas_found"), 0.0),
            Phase::Running => (
                self.progress
                    .as_ref()
                    .map(|p| self.t(&p.stage))
                    .unwrap_or_else(|| self.t("meas_running")),
                self.progress.as_ref().map_or(0.0, |p| p.fraction),
            ),
        };
        let left = match (s.phase, measuring::config()) {
            (Phase::Running, Ok(cfg)) => {
                let (f, n) = self
                    .progress
                    .as_ref()
                    .map_or((0.0, 0), |p| (f64::from(p.fraction), p.readings));
                let since = s.running_since.unwrap_or(s.started);
                let secs = cfg.seconds_left(f, n, since.elapsed().as_secs_f64(), s.expected_s);
                let mins = (secs / 60.0).ceil().max(1.0) as u32;
                self.t("meas_left").replace("{n}", &mins.to_string())
            }
            (Phase::Countdown(at), Ok(cfg)) => {
                let n = cfg
                    .lineup
                    .countdown_s
                    .saturating_sub(at.elapsed().as_secs());
                self.t("meas_starting").replace("{n}", &n.to_string())
            }
            _ => s.last_error.clone().unwrap_or_default(),
        };
        StageWords {
            title: self.t("meas_title").replace("{name}", &self.name_of(s.idx)),
            what,
            left,
            fraction,
        }
    }

    /// The window in measuring mode. With another screen: the page with Stop. With one screen: the surround itself,
    /// the line-up box, and the track at the edge.
    pub(super) fn stage_ui(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.stage else {
            return;
        };
        let surround = s.surround;
        let one_screen = s.page_on.is_none();
        let lineup = s.phase != Phase::Running;
        let shift = creep(&s.surround, s.elapsed_s());
        let box_side = self.box_points(s);
        let words = self.stage_words();
        let stop = self.t("btn_stop");
        let mut stopped = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ui, |ui| {
                if one_screen {
                    let r = ui.max_rect();
                    let cover = CoverView {
                        surround,
                        lineup,
                        side: box_side.map_or(FALLBACK_BOX_POINTS, |p| p.min(r.width() * 0.3)),
                        words: words.what,
                        shift,
                    };
                    cover.paint(ui.painter(), r);
                    let track = Rect::from_min_size(
                        pos2(r.left() + 24.0, r.bottom() - 18.0) + shift,
                        vec2(r.width() - 48.0, 3.0),
                    );
                    paint_track(ui.painter(), track, words.fraction, &surround, &words.left);
                    stopped = ui.input(|i| i.key_pressed(egui::Key::Escape));
                } else {
                    let info = PageInfo {
                        title: &words.title,
                        what: &words.what,
                        left: &words.left,
                        fraction: words.fraction,
                        stop: &stop,
                    };
                    stopped = measuring_page(ui, &info, &surround, shift);
                }
            });
        if stopped {
            self.stage_stop();
        }
    }

    /// The line-up box's side in points on the measured screen; None when the screen or the rules are unknown.
    fn box_points(&self, s: &Stage) -> Option<f32> {
        let d = &self.displays.get(s.idx)?.d;
        let cfg = measuring::config().ok()?;
        Some(cfg.box_px(d.width, edid_width_cm(d)) as f32 / d.scale_or_1())
    }

    /// Screenshot runs of the measuring screens: `measure` (line-up, the window on another screen), `measuring_one`
    /// (one screen: the cover itself, with the box and the track) and `measuring_running` (the window during a run).
    pub(super) fn stage_shot_fill(&mut self) {
        let step = self.pos.step.clone();
        if !matches!(
            step.as_str(),
            "measure" | "measuring_one" | "measuring_running"
        ) || self.displays.is_empty()
        {
            return;
        }
        self.stage_begin(0, self.calibrate_request(0));
        if let Some(s) = self.stage.as_mut() {
            match step.as_str() {
                "measuring_one" => s.page_on = None,
                "measuring_running" => {
                    s.phase = Phase::Running;
                    // 14 minutes into a calibration, as a real run would be at 46 %.
                    s.running_since = Instant::now().checked_sub(Duration::from_secs(14 * 60));
                    self.progress = Some(crate::progress::Progress {
                        stage: "stage_tone".into(),
                        readings: 180,
                        fraction: 0.46,
                        note: String::new(),
                    });
                }
                _ => {}
            }
        }
    }

    /// The white surround of the dimming readings (black patch, no black fill): drawn by the system, topmost so it
    /// covers the taskbar, with a hole the size of the patch (`read_black` draws it at scale 0.6 in the middle), so the
    /// patch is never covered whatever window is above. True while the system draws it; the window draws it otherwise.
    pub(super) fn sync_white_cover(&mut self) -> bool {
        let want = if self.shot.is_some() {
            None
        } else {
            self.overlays
                .iter()
                .find(|o| o.kind == OverlayKind::White)
                .map(|o| o.idx)
        };
        let Some(idx) = want else {
            self.white_cover = None;
            return false;
        };
        if self.white_cover.as_ref().is_some_and(|(i, _)| *i == idx) {
            return true;
        }
        let (Some(d), Ok(cfg)) = (self.displays.get(idx), measuring::config()) else {
            return false;
        };
        let d = &d.d;
        let half = (cfg.patch_px(d.height, 0.6) * 1.02 / 2.0) as i32;
        let (cx, cy) = (d.width as i32 / 2, d.height as i32 / 2);
        let scene = Scene {
            grey: 255,
            hole: Some([cx - half, cy - half, cx + half, cy + half]),
            ..Scene::default()
        };
        match cover_window::Cover::open(screen_area(d), scene) {
            Ok(c) => {
                self.white_cover = Some((idx, c));
                true
            }
            Err(_) => false,
        }
    }

    /// What a window-drawn cover of the measured screen shows; None without a stage on a known screen.
    pub(super) fn stage_cover_view(&self) -> Option<CoverView> {
        let s = self.stage.as_ref()?;
        self.displays.get(s.idx)?;
        Some(CoverView {
            surround: s.surround,
            lineup: s.phase != Phase::Running,
            side: self.box_points(s).unwrap_or(FALLBACK_BOX_POINTS),
            words: self.t("meas_lineup"),
            shift: creep(&s.surround, s.elapsed_s()),
        })
    }
}

/// Seconds a run of this kind is expected to take, before it has a pace of its own.
fn expected_s(cfg: &measuring::Config, kind: RunKind) -> f64 {
    let patches = crate::jobs::patch_count(&crate::data::patches("verify")).unwrap_or(87);
    cfg.expected_s(kind == RunKind::Calibrate, patches)
}

/// A screen in desktop pixels: left, top, right, bottom.
fn desktop_rect(d: &Display) -> stage_os::Rect {
    [d.x, d.y, d.x + d.width as i32, d.y + d.height as i32]
}

/// A screen as a cover window opens over it: left, top, width, height.
fn screen_area(d: &Display) -> (i32, i32, u32, u32) {
    (d.x, d.y, d.width, d.height)
}

/// The screen's width from its EDID, or 0 when unknown (the measuring rules then size by pixels).
fn edid_width_cm(d: &Display) -> u8 {
    d.edid.as_ref().map_or(0, |e| e.width_cm)
}

/// A 0 to 1 grey level as an 8-bit grey.
fn grey_byte(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn grey(level: f32) -> Color32 {
    Color32::from_gray(grey_byte(level))
}

/// A slow creep of a few pixels, so nothing sits perfectly still on a self-emissive panel.
fn creep(s: &Surround, elapsed_s: u64) -> egui::Vec2 {
    if s.shift_px == 0 || s.shift_every_s == 0 {
        return egui::Vec2::ZERO;
    }
    let step = (elapsed_s / s.shift_every_s) % 4;
    let d = s.shift_px as f32;
    match step {
        0 => vec2(0.0, 0.0),
        1 => vec2(d, 0.0),
        2 => vec2(d, d),
        _ => vec2(0.0, d),
    }
}

/// The line-up guide: a white box of `side` points centred at `at`, and one instruction line below it, outside the box.
fn paint_lineup(
    painter: &egui::Painter,
    at: Pos2,
    side: f32,
    instruction: &str,
    s: &Surround,
    shift: egui::Vec2,
) {
    let r = Rect::from_center_size(at, vec2(side, side));
    painter.rect_filled(r, 0.0, Color32::WHITE);
    painter.text(
        pos2(at.x, r.bottom() + side * 0.6) + shift,
        Align2::CENTER_TOP,
        instruction,
        FontId::proportional(18.0),
        grey(s.static_level.max(QUIET_TEXT)),
    );
}

/// The one-screen progress track: a fixed dim track and a slightly brighter marker of fixed length moving along it, so
/// the light on the screen is the same for every patch.
fn paint_track(
    painter: &egui::Painter,
    track: Rect,
    fraction: f32,
    s: &Surround,
    left_words: &str,
) {
    let dim = grey(s.static_level * 0.6);
    let lit = grey(s.static_level);
    painter.rect_filled(track, 0.0, dim);
    let marker_w = (track.width() * 0.06).max(4.0);
    let x = track.left() + (track.width() - marker_w) * fraction.clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_size(pos2(x, track.top()), vec2(marker_w, track.height())),
        0.0,
        lit,
    );
    painter.text(
        pos2(track.right(), track.top() - 4.0),
        Align2::RIGHT_BOTTOM,
        left_words,
        FontId::proportional(12.0),
        lit,
    );
}

/// What the measuring page on another screen says.
struct PageInfo<'a> {
    title: &'a str,
    what: &'a str,
    left: &'a str,
    fraction: f32,
    stop: &'a str,
}

/// The measuring mode of the window on another screen: black, dim grey words and a thin progress line, one Stop.
/// Returns true when Stop was pressed.
fn measuring_page(ui: &mut egui::Ui, info: &PageInfo, s: &Surround, shift: egui::Vec2) -> bool {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, Color32::BLACK);
    let main = grey(s.static_level.max(MAIN_TEXT));
    let quiet = grey(s.static_level.max(QUIET_TEXT));
    let x = rect.center().x;
    let words = |y: f32, text: &str, size: f32, colour: Color32| {
        painter.text(
            pos2(x, y) + shift,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size),
            colour,
        );
    };
    let mut y = rect.center().y - 80.0;
    words(y, info.title, 26.0, main);
    y += 40.0;
    words(y, info.what, 16.0, quiet);
    y += 34.0;
    let line = Rect::from_center_size(
        pos2(x, y) + shift,
        vec2((rect.width() - 48.0).min(520.0), 2.0),
    );
    painter.rect_filled(line, 0.0, grey(0.2));
    let mut done = line;
    done.set_width(line.width() * info.fraction.clamp(0.0, 1.0));
    painter.rect_filled(done, 0.0, grey(0.55));
    y += 26.0;
    words(y, info.left, 15.0, quiet);
    let stop_rect = Rect::from_center_size(pos2(x, y + 60.0) + shift, vec2(120.0, 44.0));
    let resp = ui.interact(
        stop_rect,
        ui.scope_id().with("measuring_stop"),
        egui::Sense::click(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // The edge is 3.7:1 against black at rest, brighter on hover and while pressed.
    let edge = if resp.is_pointer_button_down_on() {
        grey(0.75)
    } else if resp.hovered() {
        grey(0.6)
    } else {
        grey(0.4)
    };
    ui.painter().rect_stroke(
        stop_rect,
        8.0,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        stop_rect.center(),
        Align2::CENTER_CENTER,
        info.stop,
        FontId::proportional(15.0),
        main,
    );
    resp.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
}
