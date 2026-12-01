//! The comfort extras' screens and session state: the room's light, batch mode, "Check my setup", day and night profiles,
//! the before and after toggle, the Mac pre-checks and Apple's Fine-Tune numbers. Every number and word they use is in
//! `data/*.toml` and `data/ui/en.toml`; each is an optional step or a button, never on the main path.

use super::{
    App, Overlay, OverlayKind,
    theme::{
        self, Semibold, body, callout, disclosure, meta, quiet, section, status, tick_row,
        value_row,
    },
};
use crate::{
    ambient, apple,
    changes::LOG_FILE,
    compare,
    data::read_toml,
    daynight,
    jobs::{Fix, Job, Request},
    loader::PauseLog,
    naming::DisplayDirs,
    paths, setup_check, sys,
};
use eframe::egui::{self, Color32, Rect, Ui, pos2, vec2};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Deserialize)]
struct BatchCfg {
    min_screens: usize,
    default_on: bool,
}

/// Which small tool the welcome screen has open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Setup,
    DayNight,
    /// The power test: does the monitor keep its settings through a power-off?
    PowerTest,
}

/// The comfort extras' state for one visit.
pub struct Comfort {
    pub ambient: Option<ambient::Config>,
    /// The room's light, when it was measured this visit, and what it suggested (a text key of the band).
    pub room_lux: Option<f64>,
    pub ambient_band: Option<String>,
    pub ambient_note: Option<String>,
    pub ambient_error: Option<String>,
    /// The person chose to pick the target by hand although the room was measured.
    pub by_hand: bool,
    batch_cfg: Option<BatchCfg>,
    /// The person's own choice for batch mode; None until they touch it.
    pub batch: Option<bool>,
    pub setup_cfg: Option<setup_check::Config>,
    pub report: Option<setup_check::Report>,
    pub tool: Option<Tool>,
    /// Plain lines saying what the last checked change did.
    pub lines: Vec<String>,
    pub error: Option<String>,
    pub daynight: Option<daynight::Config>,
    pub compare: Option<compare::Config>,
    pub preview: Option<compare::Preview>,
    pub apple: Option<apple::Config>,
    pub mac_marks: Vec<(String, setup_check::Mark)>,
    pub chip: String,
    pub wants_compare: BTreeSet<usize>,
    pub wants_apple: BTreeSet<usize>,
    /// The day or night slot a screen's finished calibration filled.
    pub slots: BTreeMap<usize, String>,
}

impl Comfort {
    pub fn load(warn: &mut Vec<String>) -> Comfort {
        let mut keep = |e: anyhow::Error| warn.push(format!("{e:#}"));
        let ambient = ambient::config().map_err(&mut keep).ok();
        let setup_cfg = setup_check::config().map_err(&mut keep).ok();
        let daynight = daynight::config().map_err(&mut keep).ok();
        let compare = compare::config().map_err(&mut keep).ok();
        let apple = apple::config().map_err(&mut keep).ok();
        let batch_cfg = read_toml::<BatchCfg>(&paths::data_dir().join("batch.toml"))
            .map_err(&mut keep)
            .ok();
        Comfort {
            ambient,
            room_lux: None,
            ambient_band: None,
            ambient_note: None,
            ambient_error: None,
            by_hand: false,
            batch_cfg,
            batch: None,
            setup_cfg,
            report: None,
            tool: None,
            lines: vec![],
            error: None,
            daynight,
            compare,
            preview: None,
            apple,
            mac_marks: vec![],
            chip: if cfg!(target_os = "macos") {
                setup_check::chip()
            } else {
                String::new()
            },
            wants_compare: BTreeSet::new(),
            wants_apple: BTreeSet::new(),
            slots: BTreeMap::new(),
        }
    }

    /// Forget what a screen's last run left, when it is measured again.
    pub fn reset(&mut self, idx: usize) {
        self.wants_compare.remove(&idx);
        self.wants_apple.remove(&idx);
        self.slots.remove(&idx);
    }

    /// Put the screen's calibration back when a preview is showing (also what dropping it does).
    pub fn end_preview(&mut self) {
        if let Some(mut p) = self.preview.take()
            && let Err(e) = p.end()
        {
            self.error = Some(format!("{e:#}"));
        }
    }
}

/// Draw the compare picture from its shapes into `r`.
pub fn paint_scene(p: &egui::Painter, r: Rect, cfg: &compare::Config) {
    let col = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    for s in &cfg.shape {
        let rect = Rect::from_min_size(
            pos2(
                r.left() + s.x / 1000.0 * r.width(),
                r.top() + s.y / 1000.0 * r.height(),
            ),
            vec2(s.w / 1000.0 * r.width(), s.h / 1000.0 * r.height()),
        );
        match s.kind.as_str() {
            "ellipse" => {
                if let Some(c) = s.color {
                    p.add(egui::Shape::ellipse_filled(
                        rect.center(),
                        rect.size() / 2.0,
                        col(c),
                    ));
                }
            }
            "gradient" => {
                if let (Some(t), Some(b)) = (s.top, s.bottom) {
                    let mut m = egui::Mesh::default();
                    m.colored_vertex(rect.left_top(), col(t));
                    m.colored_vertex(rect.right_top(), col(t));
                    m.colored_vertex(rect.right_bottom(), col(b));
                    m.colored_vertex(rect.left_bottom(), col(b));
                    m.add_triangle(0, 1, 2);
                    m.add_triangle(0, 2, 3);
                    p.add(egui::Shape::mesh(m));
                }
            }
            _ => {
                if let Some(c) = s.color {
                    p.rect_filled(rect, 0.0, col(c));
                }
            }
        }
    }
}

impl App {
    // The room's light.

    /// The colorimeter in use has the diffuser, so the room can be measured instead of asked about.
    pub fn ambient_available(&self) -> bool {
        match (&self.comfort.ambient, self.instruments.first()) {
            (Some(cfg), Some((_, text))) => cfg.supported(text),
            _ => false,
        }
    }

    pub(super) fn on_ambient(&mut self, lux: f64) {
        self.comfort.room_lux = Some(lux);
        self.comfort.ambient_error = None;
        let computers: Vec<String> = self
            .displays
            .iter()
            .filter(|d| d.ticked)
            .map(|d| d.d.computer.clone())
            .collect();
        let bt = |k: &str| {
            self.targets
                .iter()
                .any(|(key, t)| key == k && t.curve == "bt1886")
        };
        let pick = self
            .comfort
            .ambient
            .as_ref()
            .and_then(|c| c.suggest(lux, &computers, &bt))
            .map(|(key, band, note)| (key, band.label_key.clone(), note));
        if let Some((key, band, note)) = pick {
            self.target_key = key;
            self.comfort.ambient_band = Some(band);
            self.comfort.ambient_note = note;
        }
    }

    /// The target screen's room block: measure the room, see what it suggests, and keep the list for changing it.
    pub(super) fn ambient_block(&mut self, ui: &mut Ui) {
        section(ui, &self.t("ambient_title"));
        match self.comfort.room_lux {
            None => body(ui, &self.t("ambient_body")),
            Some(l) => {
                let band = self
                    .comfort
                    .ambient_band
                    .as_ref()
                    .map(|k| self.t(k))
                    .unwrap_or_default();
                value_row(ui, &self.t("ambient_row"), &format!("{l:.0} lux"), &band);
                if let Some(k) = self.comfort.ambient_note.clone() {
                    quiet(ui, &self.t(&k));
                }
                let name = self.target().map(|t| t.title.clone()).unwrap_or_default();
                status(ui, true, &self.tf("ambient_picked", &[("target", name)]));
            }
        }
        ui.add_space(8.0);
        let label = if self.comfort.room_lux.is_some() {
            "btn_measure_again"
        } else {
            "btn_measure_room"
        };
        if theme::secondary_button(ui, &self.t(label), !self.is_busy()).clicked()
            && let Some(cfg) = self.comfort.ambient.clone()
        {
            self.comfort.ambient_error = None;
            let instrument = self.instruments.first().map_or(1, |i| i.0);
            self.spawn(Request::Ambient { instrument, cfg });
        }
        if self.busy == Some(Job::Ambient) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("ambient_reading"));
            });
        }
        if let Some(e) = self.comfort.ambient_error.clone() {
            callout(ui, &self.t("ambient_failed"), &e);
        }
        ui.add_space(8.0);
        if disclosure(ui, self.comfort.by_hand, &self.t("ambient_by_hand")).clicked() {
            self.comfort.by_hand = !self.comfort.by_hand;
        }
    }

    // Batch mode.

    /// Batch mode is on: enough screens are ticked and the person has not turned it off.
    pub fn is_batch(&self) -> bool {
        let Some(c) = &self.comfort.batch_cfg else {
            return false;
        };
        self.displays.iter().filter(|d| d.ticked).count() >= c.min_screens
            && self.comfort.batch.unwrap_or(c.default_on)
    }

    /// The screens step's batch row (only with enough screens ticked).
    pub(super) fn batch_row(&mut self, ui: &mut Ui) {
        let Some(c) = self.comfort.batch_cfg.clone() else {
            return;
        };
        if self.displays.iter().filter(|d| d.ticked).count() < c.min_screens {
            return;
        }
        ui.add_space(8.0);
        let mut on = self.comfort.batch.unwrap_or(c.default_on);
        if tick_row(ui, &mut on, &self.t("batch_row"), &self.t("batch_row_desc")).changed() {
            self.comfort.batch = Some(on);
        }
    }

    /// A screen's brightness or white step opens: the loop starts by itself when the monitor can be set from here
    /// (its Changes card still asks first), in batch mode and outside it. "Set it for me" stays for a second go.
    pub(super) fn batch_enter(&mut self, idx: usize) {
        if self.is_busy() {
            return;
        }
        match self.pos.step.as_str() {
            "brightness" => {
                let d = &self.displays[idx];
                let ddc_ok = d.ddc.as_ref().is_some_and(|i| i.has_code(0x10));
                // Not again on the way back through a step that already ran.
                if d.brightness_reached.is_some() && !self.is_batch() {
                    return;
                }
                if let (true, false, Some(nits)) = (ddc_ok, d.d.built_in, self.goal_nits(idx)) {
                    self.auto_read = false;
                    let unit = self.unit(idx);
                    let pipe = self.pipe.clone();
                    self.spawn(Request::Brightness { unit, nits, pipe });
                }
            }
            "white" => {
                let goal = self.goal_for(idx);
                self.auto_read = false;
                let unit = self.unit(idx);
                let pipe = self.pipe.clone();
                self.spawn(Request::White {
                    unit,
                    pipe,
                    goal_xy: goal.white_xy,
                });
            }
            _ => {}
        }
    }

    /// Batch mode, a step's job finished well: carry on without a click. `reached` is whether a loop got there.
    pub(super) fn batch_done(&mut self, idx: usize, reached: bool) {
        if !self.is_batch() || self.pos.display != Some(idx) {
            return;
        }
        let step = self.pos.step.clone();
        let carry = match step.as_str() {
            "monitor_setup" => {
                self.displays[idx]
                    .ddc
                    .as_ref()
                    .is_some_and(|i| i.unavailable.is_none())
                    || self.displays[idx].d.built_in
            }
            // Also when a loop stopped short of its goal: the screen is then calibrated as close as its own
            // controls bring it and the profile corrects the rest, which needs nobody in the room.
            "brightness" | "white" => {
                let _ = reached;
                true
            }
            _ => false,
        };
        if carry {
            self.next();
        }
    }

    // Check my setup and day and night (welcome screen).

    /// A unit with its stick folders made, for a change on a screen that is not being calibrated now.
    pub(super) fn unit_with_folders(&self, idx: usize) -> crate::jobs::Unit {
        let mut u = self.unit(idx);
        if u.ctx.dirs.is_none() {
            let dirs = DisplayDirs::new(&self.naming, &self.displays[idx].friendly);
            if dirs.create().is_ok() {
                u.ctx.dirs = Some(dirs);
            }
        }
        u
    }

    pub(super) fn start_setup_check(&mut self) {
        self.comfort.report = None;
        self.comfort.error = None;
        // Each screen travels with its key, name and colour-tool number as one piece, and is found again by its key
        // when the job runs: a screen number from this list is never used to pick a screen later.
        let screens = self.kept_screens();
        self.spawn(Request::SetupCheck { screens });
    }

    pub(super) fn fix(&mut self, idx: usize, fix: Fix) {
        self.comfort.lines.clear();
        self.comfort.error = None;
        let unit = self.unit_with_folders(idx);
        self.spawn(Request::Fix { unit, fix });
    }

    pub(super) fn setup_panel(&mut self, ui: &mut Ui) {
        if self.busy == Some(Job::SetupCheck) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("setup_checking"));
            });
            return;
        }
        let Some(rep) = self.comfort.report.clone() else {
            return;
        };
        ui.add_space(8.0);
        if rep.all_good() {
            status(ui, true, &self.t("setup_all_good"));
        }
        for s in &rep.screens {
            section(ui, &s.name);
            // The screen is found by its key (its monitor's id), not by its place in the list the check was made from.
            let Some(i) = self.screen_index(&s.key) else {
                quiet(ui, &self.t("stick_not_connected"));
                continue;
            };
            use setup_check::Curves;
            match &s.curves {
                Curves::Loaded(_) => status(ui, true, &self.t("setup_curves_loaded")),
                Curves::NoCurves => quiet(ui, &self.t("setup_curves_none")),
                Curves::NotLoaded => {
                    callout(
                        ui,
                        &self.t("setup_curves_lost"),
                        &self.t("setup_curves_lost_why"),
                    );
                    if theme::secondary_button(ui, &self.t("btn_load_again"), !self.is_busy())
                        .clicked()
                    {
                        self.fix(i, Fix::Curves);
                    }
                }
                Curves::Unknown(why) => callout(ui, &self.t("setup_curves_unknown"), why),
            }
            if s.no_op_chip {
                callout(
                    ui,
                    &self.t("setup_no_op_title"),
                    &self.t("setup_no_op_body"),
                );
            }
            if s.refresh_low {
                callout(
                    ui,
                    &self.tf(
                        "warn_refresh_row",
                        &[
                            ("now", format!("{:.0}", s.refresh_hz)),
                            ("best", format!("{:.0}", s.best_hz)),
                        ],
                    ),
                    "",
                );
                if cfg!(windows)
                    && theme::secondary_button(
                        ui,
                        &self.tf("btn_set_refresh", &[("hz", format!("{:.0}", s.best_hz))]),
                        !self.is_busy(),
                    )
                    .clicked()
                {
                    self.fix(i, Fix::Refresh(s.best_hz.round() as u32));
                }
            } else {
                status(ui, true, &self.t("setup_refresh_ok"));
            }
            self.monitor_findings(ui, i, s);
            self.persist_lines(ui, &s.persist);
            if let Some(p) = &s.profile {
                meta(ui, &self.tf("setup_profile", &[("name", p.clone())]));
            } else {
                meta(ui, &self.t("setup_no_profile"));
            }
        }
        match rep.loader {
            Some(true) => status(ui, true, &self.t("setup_loader_on")),
            Some(false) if cfg!(windows) => {
                callout(
                    ui,
                    &self.t("loader_needs_admin"),
                    &self.t("loader_needs_admin_why"),
                );
                if theme::secondary_button(ui, &self.t("btn_ask_windows"), !self.is_busy())
                    .clicked()
                {
                    self.spawn(Request::EnableLoader);
                }
            }
            _ => {}
        }
        self.mac_marks_block(ui, &rep.mac, &rep.mac_reminders);
        // A monitor known to forget: the opt-in to put its settings back at sign-in (off until turned on).
        if rep.screens.iter().any(|s| s.persist.forgets) {
            self.sign_in_row(ui);
        }
    }

    /// The Mac's set-up checks: what was read, and the two that cannot be read.
    pub(super) fn mac_marks_block(
        &self,
        ui: &mut Ui,
        marks: &[(String, setup_check::Mark)],
        reminders: &[String],
    ) {
        use setup_check::Mark;
        for (id, m) in marks {
            match m {
                Mark::Ok => status(ui, true, &self.t(&format!("mac_check_{id}_ok"))),
                Mark::Problem => callout(ui, &self.t(&format!("mac_check_{id}_bad")), ""),
                Mark::Unknown => quiet(ui, &self.t(&format!("mac_check_{id}_unknown"))),
            }
        }
        for r in reminders {
            quiet(ui, &self.t(&format!("mac_reminder_{r}")));
        }
    }

    pub(super) fn daynight_panel(&mut self, ui: &mut Ui) {
        let Some(cfg) = self.comfort.daynight.clone() else {
            return;
        };
        ui.add_space(8.0);
        body(ui, &self.t("daynight_body"));
        let mut any = false;
        for i in 0..self.displays.len() {
            if self.displays[i].argyll_no.is_none() {
                continue;
            }
            let dirs = DisplayDirs::new(&self.naming, &self.displays[i].friendly);
            section(ui, &self.displays[i].friendly.clone());
            ui.horizontal_wrapped(|ui| {
                for slot in &cfg.slot {
                    match cfg.profile_of(&dirs, &slot.id) {
                        Some(path) => {
                            any = true;
                            let label =
                                self.tf("btn_use_slot", &[("slot", self.t(&slot.label_key))]);
                            if theme::secondary_button(ui, &label, !self.is_busy()).clicked() {
                                self.fix(i, Fix::Switch(path));
                            }
                        }
                        None => {
                            meta(
                                ui,
                                &self.tf("daynight_none", &[("slot", self.t(&slot.label_key))]),
                            );
                        }
                    }
                }
            });
        }
        if !any {
            quiet(ui, &self.t("daynight_how"));
        }
        if self.busy == Some(Job::Fix) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("adjusting"));
            });
        }
    }

    /// A calibration was installed for the target: remember it as the screen's day or night profile.
    pub(super) fn assign_slot(&mut self, idx: usize) {
        if self.goal.as_deref() != Some("accurate") {
            return;
        }
        let (Some(cfg), Some(dirs), Some(profile)) = (
            self.comfort.daynight.clone(),
            self.displays[idx].dirs.clone(),
            self.displays[idx].profile.clone(),
        ) else {
            return;
        };
        let Some(file) = profile
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            return;
        };
        if let Ok(Some(slot)) = cfg.assign(&dirs, &self.target_key, &file) {
            self.comfort.slots.insert(idx, slot);
        }
    }

    // The Mac's pre-checks (room step).

    pub(super) fn read_mac_marks(&mut self) {
        if let Some(cfg) = &self.comfort.setup_cfg {
            self.comfort.mac_marks = setup_check::mac_checks(cfg);
        }
    }

    /// The room screen's Mac block: plugged in, Increase Contrast, the chip that cannot load curves.
    pub(super) fn mac_prechecks(&self, ui: &mut Ui) {
        if !cfg!(target_os = "macos") {
            return;
        }
        let reminders: Vec<String> = Vec::new();
        self.mac_marks_block(ui, &self.comfort.mac_marks, &reminders);
        if let Some(c) = &self.comfort.setup_cfg
            && self
                .displays
                .iter()
                .any(|d| d.ticked && c.no_op_chip(&d.d.computer, &self.comfort.chip))
        {
            callout(
                ui,
                &self.t("setup_no_op_title"),
                &self.t("setup_no_op_body"),
            );
        }
    }

    /// Minutes of warm-up a Mac's built-in screen needs at least.
    pub fn mac_warmup_floor(&self) -> u32 {
        match &self.comfort.setup_cfg {
            Some(c)
                if cfg!(target_os = "macos")
                    && self.displays.iter().any(|d| d.ticked && d.d.built_in) =>
            {
                c.mac_warmup_minutes
            }
            _ => 0,
        }
    }

    // The before and after toggle.

    pub(super) fn start_compare(&mut self, idx: usize) {
        self.comfort.end_preview();
        self.comfort.error = None;
        let Some(no) = self.displays[idx].argyll_no else {
            return;
        };
        let d = &self.displays[idx];
        // The calibration loads from the installed profile; when it could not be installed, from the stick's file.
        let profile = (!d.installed).then(|| d.profile.clone()).flatten();
        let log = d.dirs.as_ref().map(|dirs| PauseLog {
            log: dirs.backups().join(LOG_FILE),
            session: self.session_id.clone(),
            action: "before and after".into(),
            device: self.unit(idx).device(),
        });
        match compare::Preview::start(no, profile, log) {
            Ok(p) => self.comfort.preview = Some(p),
            Err(e) => self.comfort.error = Some(format!("{e:#}")),
        }
    }

    pub(super) fn s_compare(&mut self, ui: &mut Ui) {
        self.head_named(ui, "compare");
        let Some(i) = self.pos.display else { return };
        let single = self.displays.len() < 2;
        let showing_before = self
            .comfort
            .preview
            .as_ref()
            .is_some_and(|p| p.showing_before);
        ui.horizontal(|ui| {
            if theme::secondary_button(ui, &self.t("btn_show_before"), !showing_before).clicked() {
                self.compare_show(i, true);
            }
            if theme::secondary_button(ui, &self.t("btn_show_after"), showing_before).clicked() {
                self.compare_show(i, false);
            }
        });
        ui.add_space(8.0);
        status(
            ui,
            !showing_before,
            &self.t(if showing_before {
                "compare_now_before"
            } else {
                "compare_now_after"
            }),
        );
        if let Some(e) = self.comfort.error.clone() {
            callout(ui, &self.t("compare_failed"), &e);
        }
        if let Some(cfg) = self.comfort.compare.clone() {
            meta(ui, &self.t(&cfg.hold_note_key));
            // One screen: the picture is here, on the screen being compared. Several: it is on that screen, and a
            // small copy is shown here.
            let full = ui.available_width().min(640.0);
            let w = if single { full } else { full * 0.5 };
            if !single {
                body(ui, &self.t("compare_on_screen"));
            }
            let (rect, _) = ui.allocate_exact_size(vec2(w, w * 0.62), egui::Sense::hover());
            paint_scene(ui.painter(), rect, &cfg);
        }
        if cfg!(target_os = "macos")
            && self
                .comfort
                .setup_cfg
                .as_ref()
                .is_some_and(|c| c.no_op_chip(&self.displays[i].d.computer, &self.comfort.chip))
        {
            callout(ui, &self.t("setup_no_op_title"), &self.t("compare_no_op"));
        }
    }

    fn compare_show(&mut self, idx: usize, before: bool) {
        self.comfort.error = None;
        if self.comfort.preview.is_none() {
            self.start_compare(idx);
        }
        let Some(p) = &mut self.comfort.preview else {
            if self.comfort.error.is_none() {
                self.comfort.error = Some(self.texts.get("compare_no_screen"));
            }
            return;
        };
        if let Err(e) = p.show(before) {
            self.comfort.error = Some(format!("{e:#}"));
        }
    }

    /// Show the picture on the screen being compared when there is more than one screen.
    pub(super) fn compare_overlay(&mut self, idx: usize) {
        self.overlays.retain(|o| o.kind != OverlayKind::Scene);
        if self.displays.len() > 1 {
            self.overlays.push(Overlay {
                idx,
                kind: OverlayKind::Scene,
                until: None,
            });
        }
    }

    // Apple Fine-Tune.

    /// This screen has Apple's Fine-Tune Calibration (a MacBook Pro or an XDR display, on a Mac).
    pub fn apple_fine_tune_capable(&self, idx: usize) -> bool {
        let Some(d) = self.displays.get(idx) else {
            return false;
        };
        cfg!(target_os = "macos")
            && self
                .comfort
                .apple
                .as_ref()
                .is_some_and(|a| a.fine_tune.has(&d.d.computer, &d.d.name))
    }

    pub(super) fn s_apple(&mut self, ui: &mut Ui) {
        self.head_named(ui, "apple_fine_tune");
        let Some(i) = self.pos.display else { return };
        let Some(cfg) = self.comfort.apple.clone() else {
            return;
        };
        // The white the screen's preset gives as it is: this visit's own reading, else the one from the start.
        let d = &self.displays[i];
        let white = d
            .live
            .map(|r| (r.xy, r.nits))
            .or_else(|| d.before.as_ref().map(|a| (a.white_xy, a.white_nits)));
        match white {
            Some((xy, nits)) => {
                let [x, y, big_y] = cfg.fine_tune.numbers(xy, nits);
                for (label, v) in [("apple_x", x), ("apple_y", y), ("apple_lum", big_y)] {
                    ui.horizontal(|ui| {
                        value_row(ui, &self.t(label), &v, "");
                        if theme::text_button(ui, &self.t("btn_copy")).clicked() {
                            ui.ctx().copy_text(v.clone());
                        }
                    });
                }
            }
            None => quiet(ui, &self.t("apple_no_reading")),
        }
        ui.add_space(8.0);
        if theme::secondary_button(ui, &self.t("btn_read_white_now"), !self.is_busy()).clicked() {
            self.displays[i].error = None;
            let unit = self.unit(i);
            self.spawn(Request::Read(unit));
        }
        if self.busy == Some(Job::Read) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("apple_reading"));
            });
        }
        ui.add_space(12.0);
        for n in 1..=4 {
            ui.horizontal_top(|ui| {
                ui.label(
                    egui::RichText::new(format!("{n}."))
                        .size(theme::ty().body)
                        .semibold(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(self.t(&format!("apple_step_{n}")))
                            .size(theme::ty().body),
                    )
                    .wrap(),
                );
            });
        }
        ui.add_space(8.0);
        meta(ui, &self.t("apple_note"));
        if theme::secondary_button(ui, &self.t("btn_open_displays_settings"), true).clicked() {
            let _ = sys::open_settings(sys::Settings::Displays);
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
    }

    /// The done screen's line saying which day or night slot the new calibration filled.
    pub(super) fn slot_line(&self, ui: &mut Ui, i: usize) {
        if let Some(s) = self.comfort.slots.get(&i).cloned()
            && let Some(cfg) = &self.comfort.daynight
            && let Some(slot) = cfg.slot.iter().find(|x| x.id == s)
        {
            status(
                ui,
                true,
                &self.tf("done_slot", &[("slot", self.t(&slot.label_key))]),
            );
        }
    }
}
