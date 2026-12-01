//! The extras that sit on top of the main path, each one optional step: the colorimeter self-check, the by-eye fine-tune,
//! the evenness check, the PASS or FAIL verdict and the re-check reminders. Their numbers are in `data/*.toml`
//! (`validation`, `uniformity`, `finetune`, `reminders`, `observers`, `references`, `matching`), their words in
//! `data/ui/en.toml`.

use super::{
    App, EvenRun, FinePhase, FineState, Overlay, OverlayKind,
    theme::{self, Icon, body, callout, choice_row, meta, quiet, section, status, value_row},
};
use crate::{
    finetune::{self, Nudge, Route},
    flow::Pos,
    history,
    jobs::{Reading, Request},
    matching, references, uniformity, validate,
};
use eframe::egui::{self, Align2, FontId, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

impl App {
    // ---- the check: PASS or FAIL, history ---------------------------------------------------------------------------

    /// PASS or FAIL for the screen that was just measured, kept in its history with the line comparing it with the
    /// last check.
    pub(super) fn record_check(&mut self, idx: usize) {
        let Some(limits) = self.val_limits.clone() else {
            return;
        };
        let Some(a) = self.displays[idx].after.clone() else {
            return;
        };
        let goal = self.goal_for(idx);
        let matching_goal = self.goal.as_deref() != Some("accurate");
        let reference_range = if matching_goal {
            self.reference
                .analysis
                .as_ref()
                .and_then(|r| r.srgb_area_pct)
                .or_else(|| {
                    self.reference
                        .saved
                        .and_then(|i| self.refs.get(i))
                        .and_then(|r| r.range_pct)
                })
        } else {
            None
        };
        let v = validate::validate(
            &limits,
            &a,
            &validate::Aim {
                white_xy: goal.white_xy,
                curve: &goal.curve,
                nits: goal.nits,
                photometric: self.observers.photometric(&self.observer_id),
                reference_range,
            },
        );
        let mut e = history::Entry::new("check");
        e.target = if matching_goal {
            self.t("target_matched")
        } else {
            self.target().map(|t| t.title.clone()).unwrap_or_default()
        };
        e.panel_tech = self.tech_of(idx).unwrap_or_default();
        e.observer = self.observer_id.clone();
        e.correction = self.correction_name(idx);
        e.white_xy = Some(a.white_xy);
        e.nits = Some(a.white_nits);
        e.validation = Some(v.clone());
        let d = &mut self.displays[idx];
        d.drift = history::drift_line(&d.history, &e);
        d.validation = Some(v);
        if let Some(dirs) = &d.dirs {
            let _ = history::append(dirs, e.clone());
        }
        d.history.push(e);
    }

    /// How far the greys are from this screen's own curve, as a gamma difference for the verdict bands. The curve is the
    /// target's (BT.1886 from the measured black included), not one gamma number.
    pub(super) fn tone_error(&self, idx: usize, a: &crate::analyse::Analysis) -> f64 {
        let e = validate::gamma_error(a, &self.goal_for(idx).curve);
        if e.is_nan() { 9.0 } else { e }
    }

    // ---- the colorimeter self-check ----------------------------------------------------------------------------------

    /// The kit's saved reference for this screen's own model, when the self-check applies and is due.
    pub fn meter_reference(&self, idx: usize) -> Option<&references::Reference> {
        let m = self.monitor_of(idx)?;
        if m.slug.is_empty() {
            return None;
        }
        let r = references::for_library(&self.refs, &m.slug)?;
        self.observers
            .comparable(&r.observer, &self.observer_id)
            .then_some(r)
    }

    pub fn meter_check_due(&self, idx: usize) -> bool {
        let Some(d) = self.displays.get(idx) else {
            return false;
        };
        if d.meter.is_some() || d.meter_skipped || self.meter_reference(idx).is_none() {
            return false;
        }
        self.rem_rules
            .as_ref()
            .is_some_and(|r| history::meter_due(&d.history, r, chrono::Local::now().date_naive()))
    }

    pub(super) fn on_meter(&mut self, idx: usize, r: Reading) {
        if self
            .fine
            .as_ref()
            .is_some_and(|f| f.phase == FinePhase::Measuring)
        {
            self.on_fine_measured(idx, r);
            return;
        }
        let (Some(limits), Some(reference)) =
            (self.val_limits.clone(), self.meter_reference(idx).cloned())
        else {
            return;
        };
        let sc = validate::self_check(&limits, &reference, r.xy, r.nits);
        let mut e = history::Entry::new("meter");
        e.panel_tech = self.tech_of(idx).unwrap_or_default();
        e.observer = self.observer_id.clone();
        e.correction = self.correction_name(idx);
        e.white_xy = Some(r.xy);
        e.nits = Some(r.nits);
        e.meter = Some(sc.clone());
        let d = &mut self.displays[idx];
        d.meter = Some(sc);
        if let Some(dirs) = &d.dirs {
            let _ = history::append(dirs, e.clone());
        }
        d.history.push(e);
    }

    pub(super) fn s_meter_check(&mut self, ui: &mut Ui) {
        self.head_named(ui, "meter_check");
        let Some(i) = self.pos.display else { return };
        let Some(r) = self.meter_reference(i).cloned() else {
            quiet(ui, &self.t("meter_none"));
            return;
        };
        meta(
            ui,
            &self.tf(
                "meter_reference_line",
                &[
                    ("name", r.name.clone()),
                    ("nits", format!("{:.1}", r.nits)),
                    ("x", format!("{:.4}", r.white_xy[0])),
                    ("y", format!("{:.4}", r.white_xy[1])),
                    ("date", r.measured.clone()),
                ],
            ),
        );
        ui.add_space(8.0);
        if self.busy == Some(crate::jobs::Job::Meter) {
            self.progress_inline(ui, "meter_progress");
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
        if let Some(sc) = self.displays[i].meter.clone() {
            // A mismatch is worded as "the colorimeter or the screen has changed", never as a fault in the colorimeter.
            status(
                ui,
                sc.pass,
                &self.t(if sc.pass { "meter_ok" } else { "meter_off" }),
            );
            value_row(
                ui,
                &self.t("row_meter_white"),
                &format!("{:.4} du'v'", sc.duv),
                &self.tf("meter_limit", &[("limit", format!("{:.4}", sc.max_duv))]),
            );
            value_row(
                ui,
                &self.t("row_meter_nits"),
                &format!("{:.1}%", sc.nits_pct),
                &self.tf(
                    "meter_limit_pct",
                    &[("limit", format!("{:.0}", sc.max_nits_pct))],
                ),
            );
            if !sc.pass {
                quiet(ui, &self.t("meter_off_why"));
            }
        }
    }

    // ---- the evenness check ------------------------------------------------------------------------------------------

    fn even_size(&self, idx: usize) -> usize {
        self.uni_cfg
            .as_ref()
            .and_then(|c| c.grid.get(&self.displays[idx].even.grid))
            .map_or(3, |g| g.size)
    }

    fn even_points(&self, idx: usize) -> Vec<uniformity::Point> {
        let reach = self.uni_cfg.as_ref().map_or(0.8, |c| c.reach);
        uniformity::points(self.even_size(idx), reach)
    }

    /// The ring that shows where the colorimeter goes for the next point (only with two or more screens, as for the
    /// circle of the hanging step: with one screen the program's own window is on it).
    pub(super) fn even_spot(&mut self, idx: usize) {
        self.overlays
            .retain(|o| !matches!(o.kind, OverlayKind::Spot(..)));
        if self.shot.is_some()
            || self.displays.len() < 2
            || self.displays[idx].even.summary.is_some()
        {
            return;
        }
        let n = self.displays[idx].even.readings.len();
        if let Some(p) = self.even_points(idx).get(n) {
            self.overlays.push(Overlay {
                idx,
                kind: OverlayKind::Spot((p.ho * 1000.0) as u16, (p.vo * 1000.0) as u16),
                until: None,
            });
        }
    }

    pub(super) fn even_measure(&mut self, idx: usize) {
        let Some(cfg) = self.uni_cfg.clone() else {
            return;
        };
        let n = self.displays[idx].even.readings.len();
        let Some(p) = self.even_points(idx).get(n).copied() else {
            return;
        };
        self.displays[idx].error = None;
        let unit = self.unit(idx);
        self.spawn(Request::Point {
            unit,
            cfg,
            at: (p.ho, p.vo),
        });
    }

    pub(super) fn on_point(&mut self, idx: usize, rd: uniformity::Reading) {
        self.displays[idx].even.readings.push(rd);
        let size = self.even_size(idx);
        if self.displays[idx].even.readings.len() < size * size {
            self.even_spot(idx);
            return;
        }
        let Some(cfg) = self.uni_cfg.clone() else {
            return;
        };
        let readings = self.displays[idx].even.readings.clone();
        match uniformity::analyse(&cfg, size, &readings) {
            Ok(s) => {
                let mut e = history::Entry::new("evenness");
                e.panel_tech = self.tech_of(idx).unwrap_or_default();
                e.observer = self.observer_id.clone();
                e.correction = self.correction_name(idx);
                e.evenness = Some(s.clone());
                let d = &mut self.displays[idx];
                d.even.summary = Some(s);
                if let Some(dirs) = &d.dirs {
                    let _ = history::append(dirs, e.clone());
                }
                d.history.push(e);
                self.overlays
                    .retain(|o| !matches!(o.kind, OverlayKind::Spot(..)));
                crate::sys::chime();
                self.rank_best();
            }
            Err(e) => {
                self.displays[idx].even = EvenRun::default();
                self.fail(idx, format!("{e:#}"));
            }
        }
    }

    pub(super) fn s_evenness(&mut self, ui: &mut Ui) {
        self.head_named(ui, "evenness");
        let Some(i) = self.pos.display else { return };
        let Some(cfg) = self.uni_cfg.clone() else {
            quiet(ui, &self.t("evenness_unavailable"));
            return;
        };
        if self.displays[i].even.grid.is_empty() {
            self.displays[i].even.grid = cfg.default_grid.clone();
        }
        let started = !self.displays[i].even.readings.is_empty();
        let done = self.displays[i].even.summary.is_some();
        if !started && !done {
            for (key, g) in &cfg.grid {
                let desc = self.tf("evenness_grid_desc", &[("min", g.minutes.to_string())]);
                if choice_row(ui, self.displays[i].even.grid == *key, key, &desc).clicked() {
                    self.displays[i].even.grid = key.clone();
                }
            }
            ui.add_space(8.0);
        }
        if self.busy == Some(crate::jobs::Job::Point) {
            self.progress_inline(ui, "evenness_progress");
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
        let size = self.even_size(i);
        let points = self.even_points(i);
        let n = self.displays[i].even.readings.len();
        if !done {
            if n < points.len() {
                body(
                    ui,
                    &self.tf(
                        "evenness_point",
                        &[
                            ("n", (n + 1).to_string()),
                            ("total", points.len().to_string()),
                        ],
                    ),
                );
                quiet(ui, &self.t("evenness_place"));
            }
            self.draw_grid(ui, size, None, n);
            return;
        }
        let Some(s) = self.displays[i].even.summary.clone() else {
            return;
        };
        status(
            ui,
            s.pass,
            &self.t(if s.pass {
                "evenness_pass"
            } else {
                "evenness_attention"
            }),
        );
        self.draw_grid(ui, size, Some(&s), n);
        ui.add_space(8.0);
        value_row(
            ui,
            &self.t("row_even_lum"),
            &format!("{:.1}%", s.worst_lum_pct),
            &self.tf(
                "evenness_lum_limit",
                &[("limit", format!("{:.0}", cfg.limits.good_lum_pct))],
            ),
        );
        value_row(
            ui,
            &self.t("row_even_colour"),
            &format!("{:.4} du'v'", s.worst_duv),
            &self.tf(
                "evenness_colour_limit",
                &[("limit", format!("{:.3}", cfg.limits.good_duv))],
            ),
        );
        value_row(
            ui,
            &self.t("row_even_points"),
            &format!("{} of {}", s.good, s.points.len()),
            "",
        );
        meta(ui, &self.t("evenness_legend"));
    }

    /// The grid: the points measured so far marked, the next one outlined; when finished, each point is drawn with its
    /// luminance error and a tick, a mark or a cross (never colour alone).
    fn draw_grid(&self, ui: &mut Ui, size: usize, s: Option<&uniformity::Summary>, next: usize) {
        let p = theme::palette_of(ui);
        let cell = (ui.available_width() / size as f32).clamp(40.0, 84.0);
        let (rect, _) =
            ui.allocate_exact_size(vec2(cell * size as f32, cell * size as f32), Sense::hover());
        let painter = ui.painter_at(rect);
        for r in 0..size {
            for c in 0..size {
                let i = r * size + c;
                let tl = rect.min + vec2(c as f32 * cell, r as f32 * cell);
                let cr = egui::Rect::from_min_size(tl, vec2(cell, cell)).shrink(3.0);
                painter.rect_filled(cr, 6.0, p.raised);
                let (col, icon, label) = match s.and_then(|s| s.points.get(i)) {
                    Some(pt) => {
                        let (col, icon) = match pt.band {
                            uniformity::Band::Good => (p.good, Icon::Tick),
                            uniformity::Band::Fair => (p.text2, Icon::Warn),
                            uniformity::Band::Poor => (p.bad, Icon::Cross),
                        };
                        let lum = if pt.white_lum_pct.abs() >= pt.grey_lum_pct.abs() {
                            pt.white_lum_pct
                        } else {
                            pt.grey_lum_pct
                        };
                        (col, Some(icon), format!("{lum:+.0}%"))
                    }
                    None if i < next => (p.text3, Some(Icon::Tick), String::new()),
                    None => (p.hairline, None, String::new()),
                };
                let stroke = if s.is_none() && i == next {
                    Stroke::new(2.5, p.accent)
                } else {
                    Stroke::new(1.5, col)
                };
                painter.rect_stroke(cr, 6.0, stroke, StrokeKind::Inside);
                if let Some(ic) = icon {
                    let ir = egui::Rect::from_center_size(
                        cr.center() - vec2(0.0, 8.0),
                        vec2(18.0, 18.0),
                    );
                    theme::paint_icon(&painter, ir, ic, col);
                }
                if !label.is_empty() {
                    painter.text(
                        cr.center() + vec2(0.0, 14.0),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(14.0),
                        p.text,
                    );
                }
            }
        }
    }

    // ---- by-eye fine-tune ----------------------------------------------------------------------------------------------

    pub(super) fn start_fine(&mut self, idx: usize) {
        let base = self.goal_for(idx).white_xy;
        self.fine = Some(FineState {
            idx,
            nudge: Nudge::default(),
            extended: false,
            viewers: vec![],
            phase: FinePhase::Nudging,
            base_xy: base,
            result: None,
        });
    }

    pub(super) fn finish_fine(&mut self, key: &'static str) {
        if let Some(f) = &mut self.fine {
            f.phase = FinePhase::Done;
            f.result = Some(key);
        }
        self.overlays
            .retain(|o| !matches!(o.kind, OverlayKind::Patches(..)));
    }

    /// The screen the patches are compared with: the reference when it is connected, else another connected screen.
    fn fine_partner(&self, idx: usize) -> Option<usize> {
        self.ref_connected()
            .filter(|r| *r != idx)
            .or_else(|| (0..self.displays.len()).find(|i| *i != idx))
    }

    /// The patches on both screens, at the same luminance, with this screen's own showing the nudged white.
    fn fine_overlays(&mut self) {
        self.overlays
            .retain(|o| !matches!(o.kind, OverlayKind::Patches(..)));
        let (Some(f), Some(rules)) = (&self.fine, &self.fine_rules) else {
            return;
        };
        if self.shot.is_some() || f.phase != FinePhase::Nudging {
            return;
        }
        let Some(partner) = self.fine_partner(f.idx) else {
            return;
        };
        let d = &self.displays[f.idx];
        let a = d.after.as_ref().or(d.before.as_ref());
        let gamma = self.goal_for(f.idx).gamma();
        let nits_of = |i: usize| {
            self.displays[i]
                .after
                .as_ref()
                .or(self.displays[i].before.as_ref())
                .map(|a| a.white_nits)
                .or_else(|| {
                    self.reference
                        .analysis
                        .as_ref()
                        .filter(|_| self.ref_connected() == Some(i))
                        .map(|a| a.white_nits)
                })
        };
        let (nt, np) = (nits_of(f.idx), nits_of(partner));
        let new_xy = finetune::target_xy(f.base_xy, f.nudge);
        let cur_xy = a.map_or(f.base_xy, |a| a.white_xy);
        let prim = a.and_then(|a| a.primaries);
        let level = |pct: f64| {
            let l = pct / 100.0;
            match (nt, np) {
                (Some(t), Some(p)) => finetune::matched_codes(l, (t, gamma), (p, gamma)),
                _ => (l, l),
            }
        };
        let (w_t, w_p) = level(rules.patch.white_level);
        let (g_t, g_p) = level(rules.patch.grey_level);
        let grey = |c: f64| {
            let v = (c * 255.0).round() as u8;
            [v; 3]
        };
        let mine = |c: f64| finetune::preview_rgb(c, gamma, prim, cur_xy, new_xy);
        let (idx, mine_w, mine_g) = (f.idx, mine(w_t), mine(g_t));
        self.overlays.push(Overlay {
            idx: partner,
            kind: OverlayKind::Patches(grey(w_p), grey(g_p)),
            until: None,
        });
        self.overlays.push(Overlay {
            idx,
            kind: OverlayKind::Patches(mine_w, mine_g),
            until: None,
        });
    }

    pub(super) fn fine_same(&mut self) {
        let Some(f) = &mut self.fine else { return };
        f.viewers.push(f.nudge);
    }

    /// Apply what the viewers chose: nothing when it is too small to repeat, the monitor's gains when it is small, a new
    /// calibration when it is larger (or the monitor has no gains).
    pub(super) fn fine_apply(&mut self) {
        let (Some(rules), Some(f)) = (self.fine_rules.clone(), self.fine.as_ref()) else {
            return;
        };
        let idx = f.idx;
        let chosen = finetune::mean(&f.viewers);
        let target = finetune::target_xy(f.base_xy, chosen);
        let has_gains = self.displays[idx]
            .ddc
            .as_ref()
            .is_some_and(crate::jobs::DdcInfo::has_gains);
        self.overlays
            .retain(|o| !matches!(o.kind, OverlayKind::Patches(..)));
        self.displays[idx].wants_fine_tune = false;
        match finetune::route(&rules, chosen, has_gains) {
            Route::Ignore => {
                self.finish_fine("fine_ignored");
            }
            Route::Gains => {
                if let Some(f) = &mut self.fine {
                    f.phase = FinePhase::Applying;
                    f.nudge = chosen;
                }
                let (unit, pipe) = (self.unit(idx), self.pipe.clone());
                self.displays[idx].error = None;
                self.spawn(Request::White {
                    unit,
                    pipe,
                    goal_xy: target,
                });
            }
            Route::Recalibrate => {
                // The new white becomes this screen's target at once; the calibration that follows aims at it and the
                // check measures what it reached.
                self.keep_fine_target(idx, target);
                self.finish_fine("fine_recalibrating");
                self.archive_round(idx);
                let d = &mut self.displays[idx];
                d.profile = None;
                d.cal = None;
                d.after = None;
                d.validation = None;
                d.installed = false;
                d.finished = false;
                d.rounds += 1;
                self.go(Pos::new("measure", Some(idx)));
            }
        }
    }

    /// Keep a white found by eye as this screen's target for the observer, correction file and pair in use.
    fn keep_fine_target(&mut self, idx: usize, xy: [f64; 2]) {
        let viewers = self
            .fine
            .as_ref()
            .map(|f| f.viewers.clone())
            .unwrap_or_default();
        let stored = finetune::Stored {
            observer: self.observer_id.clone(),
            correction: self.correction_name(idx),
            pair: self.pair_key(),
            white_xy: xy,
            viewers,
            date: chrono::Local::now().format("%Y-%m-%d").to_string(),
        };
        let d = &mut self.displays[idx];
        d.fine_xy = Some(xy);
        if let Some(dirs) = &d.dirs
            && finetune::store(dirs, stored).is_ok()
        {
            d.stored = finetune::load(dirs);
        }
        let mut e = history::Entry::new("fine-tune");
        e.panel_tech = self.tech_of(idx).unwrap_or_default();
        e.observer = self.observer_id.clone();
        e.correction = self.correction_name(idx);
        e.white_xy = Some(xy);
        let d = &mut self.displays[idx];
        if let Some(dirs) = &d.dirs {
            let _ = history::append(dirs, e.clone());
        }
        d.history.push(e);
    }

    /// The white was measured again after the gains moved it: that reading is the screen's new target.
    pub(super) fn on_fine_measured(&mut self, idx: usize, r: Reading) {
        self.keep_fine_target(idx, r.xy);
        self.finish_fine("fine_done");
        crate::sys::chime();
    }

    pub(super) fn s_fine_tune(&mut self, ui: &mut Ui) {
        self.head_named(ui, "fine_tune");
        let Some(i) = self.pos.display else { return };
        let Some(rules) = self.fine_rules.clone() else {
            quiet(ui, &self.t("fine_unavailable"));
            return;
        };
        if self.fine.as_ref().is_none_or(|f| f.idx != i) {
            self.start_fine(i);
        }
        let Some(phase) = self.fine.as_ref().map(|f| f.phase) else {
            return;
        };
        match phase {
            FinePhase::Nudging => {
                self.fine_overlays();
                if self.fine_partner(i).is_none() {
                    quiet(ui, &self.t("fine_other_device"));
                }
                self.fine_pad(ui, &rules);
            }
            FinePhase::Applying | FinePhase::Measuring => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    quiet(
                        ui,
                        &self.t(if phase == FinePhase::Applying {
                            "fine_applying"
                        } else {
                            "fine_measuring"
                        }),
                    );
                });
            }
            FinePhase::Done => {
                if let Some(k) = self.fine.as_ref().and_then(|f| f.result) {
                    status(
                        ui,
                        k == "fine_done" || k == "fine_recalibrating",
                        &self.t(k),
                    );
                }
                if let Some(xy) = self.displays[i].fine_xy {
                    meta(
                        ui,
                        &self.tf(
                            "fine_target_line",
                            &[
                                ("x", format!("{:.4}", xy[0])),
                                ("y", format!("{:.4}", xy[1])),
                            ],
                        ),
                    );
                }
            }
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
    }

    /// The pad: a square showing the box of nudges, a dot where this viewer has put it, four arrows (one step each) and
    /// the buttons for a wider box, a second viewer and starting again.
    fn fine_pad(&mut self, ui: &mut Ui, rules: &finetune::Rules) {
        let Some(f) = &mut self.fine else { return };
        let p = theme::palette_of(ui);
        let half = if f.extended {
            rules.pad.extended_half
        } else {
            rules.pad.half
        };
        let side = ui.available_width().clamp(160.0, 260.0);
        ui.vertical_centered(|ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_stroke(rect, 8.0, Stroke::new(1.0, p.hairline), StrokeKind::Inside);
            let c = rect.center();
            painter.line_segment(
                [pos2(rect.left(), c.y), pos2(rect.right(), c.y)],
                Stroke::new(1.0, p.hairline),
            );
            painter.line_segment(
                [pos2(c.x, rect.top()), pos2(c.x, rect.bottom())],
                Stroke::new(1.0, p.hairline),
            );
            // The ignore zone: under this a nudge is below what one viewer can repeat.
            let ig = (rules.pad.ignore_below / half) as f32 * side / 2.0;
            painter.circle_stroke(c, ig, Stroke::new(1.0, p.text3));
            let r = side / 2.0;
            if (resp.clicked() || resp.dragged())
                && let Some(pos) = resp.interact_pointer_pos()
            {
                f.nudge = Nudge::from_box(
                    &rules.pad,
                    half,
                    f64::from((pos.x - c.x) / r),
                    f64::from(-(pos.y - c.y) / r),
                );
            }
            let dot = pos2(
                c.x + (f.nudge.du / half) as f32 * r,
                c.y - (f.nudge.dv / half) as f32 * r,
            );
            painter.circle_filled(dot, 7.0, p.accent);
            for (txt, at, al) in [
                (
                    "fine_axis_top",
                    pos2(c.x, rect.top() + 12.0),
                    Align2::CENTER_CENTER,
                ),
                (
                    "fine_axis_bottom",
                    pos2(c.x, rect.bottom() - 12.0),
                    Align2::CENTER_CENTER,
                ),
                (
                    "fine_axis_left",
                    pos2(rect.left() + 6.0, c.y - 12.0),
                    Align2::LEFT_CENTER,
                ),
                (
                    "fine_axis_right",
                    pos2(rect.right() - 6.0, c.y - 12.0),
                    Align2::RIGHT_CENTER,
                ),
            ] {
                painter.text(
                    at,
                    al,
                    self.texts.get(txt),
                    FontId::proportional(14.0),
                    p.text3,
                );
            }
        });
        ui.add_space(8.0);
        let Some(f) = &mut self.fine else { return };
        ui.horizontal_wrapped(|ui| {
            for (key, du, dv) in [
                ("fine_btn_left", -1, 0),
                ("fine_btn_right", 1, 0),
                ("fine_btn_up", 0, 1),
                ("fine_btn_down", 0, -1),
            ] {
                if theme::secondary_button(ui, &self.texts.get(key), true).clicked() {
                    f.nudge = f.nudge.stepped(&rules.pad, half, du, dv);
                }
            }
            if theme::text_button(ui, &self.texts.get("fine_btn_reset")).clicked() {
                f.nudge = Nudge::default();
            }
        });
        let len = f.nudge.len();
        meta(
            ui,
            &self.texts.fmt(
                if len < rules.pad.ignore_below {
                    "fine_size_tiny"
                } else {
                    "fine_size"
                },
                &[
                    ("size", format!("{len:.4}")),
                    ("ignore", format!("{:.3}", rules.pad.ignore_below)),
                ],
            ),
        );
        ui.horizontal_wrapped(|ui| {
            let wider = if f.extended {
                "fine_btn_narrower"
            } else {
                "fine_btn_wider"
            };
            if theme::text_button(ui, &self.texts.get(wider)).clicked() {
                f.extended = !f.extended;
                let h = if f.extended {
                    rules.pad.extended_half
                } else {
                    rules.pad.half
                };
                f.nudge = f.nudge.stepped(&rules.pad, h, 0, 0);
            }
        });
        if !f.viewers.is_empty() {
            section(ui, &self.texts.get("fine_viewers"));
            for (n, v) in f.viewers.iter().enumerate() {
                value_row(
                    ui,
                    &self
                        .texts
                        .fmt("fine_viewer_n", &[("n", (n + 1).to_string())]),
                    &format!("{:.4}", v.len()),
                    "",
                );
            }
            if rules.apply.second_viewer {
                quiet(ui, &self.texts.get("fine_second_viewer"));
                if theme::secondary_button(ui, &self.texts.get("btn_another_viewer"), true)
                    .clicked()
                {
                    f.nudge = Nudge::default();
                }
            }
        }
    }

    // ---- the "done" screen: verdict and extras ----------------------------------------------------------------------

    /// PASS or FAIL with each check, the line comparing with the last time, and the buttons for the extras.
    pub(super) fn done_extras(&mut self, ui: &mut Ui, i: usize) {
        if let Some(v) = self.displays[i].validation.clone() {
            ui.add_space(8.0);
            status(
                ui,
                v.pass,
                &self.t(if v.pass {
                    "validation_pass"
                } else {
                    "validation_fail"
                }),
            );
            for c in v.checks.iter().filter(|c| !c.pass) {
                let key = format!("check_{}", c.id);
                quiet(
                    ui,
                    &self.tf(
                        &key,
                        &[
                            ("value", fmt_check(&c.id, c.value)),
                            ("limit", fmt_check(&c.id, c.limit)),
                        ],
                    ),
                );
            }
        }
        if let Some(dr) = self.displays[i].drift.clone() {
            meta(ui, &self.tf("done_since", &[("line", dr)]));
        }
        self.slot_line(ui, i);
        self.extras_card(ui, i);
    }

    // ---- the welcome screen: reminders --------------------------------------------------------------------------------

    pub(super) fn welcome_reminders(&self, ui: &mut Ui) {
        if self.reminders.is_empty() {
            return;
        }
        ui.add_space(8.0);
        section(ui, &self.t("reminders_title"));
        for r in &self.reminders {
            let text = match r.days {
                Some(d) => self.tf(
                    &format!("reminder_{}", r.kind),
                    &[("name", r.name.clone()), ("days", d.to_string())],
                ),
                None => self.tf(
                    &format!("reminder_{}_never", r.kind),
                    &[("name", r.name.clone())],
                ),
            };
            body(ui, &text);
        }
    }

    // ---- the target screen: observer ----------------------------------------------------------------------------------

    /// The observer choice, one tap in (`More choices`).
    pub(super) fn observer_choices(&mut self, ui: &mut Ui) {
        section(ui, &self.t("observer_title"));
        let list: Vec<_> = self
            .observers
            .choices()
            .map(|o| (o.id.clone(), o.label.clone(), o.note.clone(), o.needs_ccss))
            .collect();
        // Screens with no spectral correction cannot use an observer that needs one.
        let all_ccss = self
            .displays
            .iter()
            .enumerate()
            .filter(|(_, d)| d.ticked)
            .all(|(i, _)| {
                crate::observer::CorrectionKind::of(self.ccss_of(i).as_deref())
                    == crate::observer::CorrectionKind::Ccss
            });
        for (id, label, note, needs) in list {
            let blocked = needs && !all_ccss;
            let desc = if blocked {
                format!("{note} {}", self.t("observer_needs_ccss"))
            } else {
                note
            };
            if choice_row(ui, self.observer_id == id, &label, &desc).clicked() && !blocked {
                self.observer_id = id;
            }
        }
        meta(ui, &self.t("observer_never_mix"));
    }

    // ---- the reference screen: saved references ---------------------------------------------------------------------

    /// The saved references as rows of the "which screen do you trust" list.
    pub(super) fn saved_reference_rows(&mut self, ui: &mut Ui) {
        for i in 0..self.refs.len() {
            let r = self.refs[i].clone();
            let limits = r.limits(
                &self.observers,
                &self.observer_id,
                &self.reference_correction_for_limits(),
            );
            let blocked = limits.iter().any(references::Limit::blocks);
            let mut desc = self.tf(
                if r.saved {
                    "ref_saved_desc"
                } else {
                    "ref_kit_desc"
                },
                &[
                    ("nits", format!("{:.0}", r.nits)),
                    ("curve", curve_words(&r)),
                    ("date", r.measured.clone()),
                ],
            );
            for l in &limits {
                desc.push(' ');
                desc.push_str(&self.t(l.key()));
            }
            let sel = self.reference.saved == Some(i);
            if choice_row(ui, sel, &r.name, &desc).clicked() && !blocked {
                self.reference.saved = Some(i);
                self.reference.idx = None;
                self.reference.unconnected = false;
                self.reference.analysis = None;
                self.reference.kind = None;
                self.reference.reading = Some(Reading {
                    nits: r.nits,
                    xy: r.white_xy,
                    uv: crate::solve::uv_from_xy(r.white_xy),
                    duv: crate::solve::uv_distance(
                        crate::solve::uv_from_xy(r.white_xy),
                        crate::solve::D65_UV,
                    ),
                });
            }
        }
    }

    /// The correction file the screens being worked on use (the first one's), for comparing with a reference's.
    fn reference_correction_for_limits(&self) -> String {
        (0..self.displays.len())
            .find(|i| self.displays[*i].ticked)
            .map(|i| self.correction_name(i))
            .unwrap_or_default()
    }

    /// Save what was just measured as a reference on the stick.
    pub(super) fn save_as_reference(&mut self, idx: usize) -> Option<String> {
        let a = self.displays[idx].after.clone()?;
        let goal = self.goal_for(idx);
        let r = references::Reference::from_measurement(
            &self.name_of(idx),
            self.monitor_of(idx)
                .map(|m| m.slug.clone())
                .filter(|s| !s.is_empty()),
            &self.tech_of(idx).unwrap_or_default(),
            &a,
            &goal.curve,
            &self.observer_id,
            &self.correction_name(idx),
            &std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_default(),
        );
        match references::save(&r) {
            Ok(_) => {
                self.refs = references::load_all();
                None
            }
            Err(e) => Some(format!("{e:#}")),
        }
    }

    /// What cannot be matched, with the data's own limits, for the "What can be matched" screen.
    pub(super) fn match_rows(
        &self,
        idx: usize,
        goal: matching::Goal,
        max_nits: f64,
        range_pct: Option<f64>,
    ) -> Vec<matching::Match> {
        let Some(cfg) = &self.match_cfg else {
            return vec![];
        };
        let slug = self.monitor_of(idx).map(|m| m.slug.as_str());
        matching::feasible(
            cfg,
            goal,
            &matching::Candidate {
                max_nits,
                range_pct,
                slug,
                mac: cfg!(target_os = "macos") && self.displays[idx].d.built_in,
            },
        )
    }
}

/// A saved reference's curve in plain words ("BT.1886 2.4").
pub fn curve_words(r: &references::Reference) -> String {
    match (r.curve.as_str(), r.gamma) {
        ("bt1886", Some(g)) => format!("BT.1886 {g:.1}"),
        ("srgb", _) => "sRGB".into(),
        (_, Some(g)) => format!("{g:.1}"),
        _ => "2.2".into(),
    }
}

/// A check's number as the sentence shows it.
fn fmt_check(id: &str, v: f64) -> String {
    match id {
        "white" => format!("{v:.4}"),
        "brightness" => format!("{v:.1}"),
        "range" => format!("{:.0}", v * 100.0),
        _ => format!("{v:.1}"),
    }
}
