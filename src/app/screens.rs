//! One method per screen of `docs/ui-flow.md`. The words are looked up by key in `data/ui/en.toml`; the order of the
//! screens is `data/flow.toml`. Buttons in the bottom bar are decided in `App::bar`.

use super::{
    App, Dimming, Overlay, OverlayKind,
    theme::{
        self, Semibold, body, callout, choice_row, hairline, meta, quiet, section, status,
        tick_row, title, value_row,
    },
};
use crate::{
    data,
    flow::Pos,
    jobs::{Fix, Job, Request, UndoWhat},
    matching, sys,
};
use eframe::egui::{self, Ui};
use std::time::{Duration, Instant};

/// The colorimeter's name for a person: Argyll lists it as `hid:/12 (X-Rite i1 DisplayPro, ColorMunki Display)`; the port
/// and the second name are for the tools, not for people.
fn instrument_label(text: &str) -> String {
    match (text.find('('), text.rfind(')')) {
        (Some(a), Some(b)) if a < b => text[a + 1..b]
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
        _ => text.to_string(),
    }
}

fn inches(d: &crate::display::Display) -> Option<f64> {
    crate::data::display_inches(d)
}

impl App {
    pub(super) fn screen(&mut self, ui: &mut Ui) {
        let step = self.pos.step.clone();
        if self.pos.display.is_some_and(|i| i >= self.displays.len()) {
            // The screens are still being looked for.
            ui.spinner();
            return;
        }
        match step.as_str() {
            "mode_choice" => self.s_mode_choice(ui),
            "install" => self.s_install(ui),
            "palette" => self.s_palette(ui),
            "welcome" => self.s_welcome(ui),
            "extras" => self.s_extras(ui),
            "plug_in" => self.s_plug_in(ui),
            "room" => self.s_room(ui),
            "goal" => self.s_goal(ui),
            "screens" => self.s_screens(ui),
            "target" => self.s_target(ui),
            "ref_pick" => self.s_ref_pick(ui),
            "ref_measure" => self.s_ref_measure(ui),
            "quick_check" => self.s_quick_check(ui),
            "best_pick" => self.s_best_pick(ui),
            "monitor_setup" => self.s_monitor_setup(ui),
            "hang" => self.s_hang(ui),
            "dimming_check" => self.s_dimming(ui),
            "ref_limits" => self.s_ref_limits(ui),
            "brightness" => self.s_brightness(ui),
            "white" => self.s_white(ui),
            "measure" => self.s_progress(ui, "measure"),
            "verify" => self.s_progress(ui, "verify"),
            "meter_check" => self.s_meter_check(ui),
            "fine_tune" => self.s_fine_tune(ui),
            "evenness" => self.s_evenness(ui),
            "compare" => self.s_compare(ui),
            "apple_fine_tune" => self.s_apple(ui),
            "hdr" => self.s_hdr(ui),
            "lut" => self.s_lut(ui),
            "tv_setup" => self.s_tv_setup(ui),
            "tv_patterns" => self.s_tv_patterns(ui),
            "tv_meter" => self.s_tv_meter(ui),
            "tv_control" => self.s_tv_control(ui),
            "tv_done" => self.s_tv_done(ui),
            "screen_done" => self.s_done(ui),
            "finish" => self.s_finish(ui),
            other => title(ui, &format!("[{other}]")),
        }
        if let Some(n) = self.note.clone()
            && !matches!(self.pos.step.as_str(), "measure" | "verify")
        {
            ui.add_space(8.0);
            callout(ui, &n, "");
        }
    }

    pub(super) fn head(&self, ui: &mut Ui, step: &str) {
        title(ui, &self.t(&format!("{step}_title")));
        let b = self.t(&format!("{step}_body"));
        if !b.is_empty() && !b.starts_with('[') {
            body(ui, &b);
        }
        ui.add_space(16.0);
    }

    fn name(&self) -> String {
        self.pos
            .display
            .map(|i| self.name_of(i))
            .unwrap_or_default()
    }

    pub(super) fn head_named(&self, ui: &mut Ui, step: &str) {
        title(
            ui,
            &self.tf(&format!("{step}_title"), &[("name", self.name())]),
        );
        let b = self.tf(&format!("{step}_body"), &[("name", self.name())]);
        if !b.is_empty() && !b.starts_with('[') {
            body(ui, &b);
        }
        ui.add_space(16.0);
    }

    // Steps 1 to 5.

    fn s_welcome(&mut self, ui: &mut Ui) {
        if crate::paths::translocated() {
            // The stick's data cannot be read from here, so the words are built in.
            title(ui, "Open it straight from the stick");
            body(ui, crate::paths::TRANSLOCATED_STEPS);
            return;
        }
        self.head(ui, "welcome");
        let line1 = if crate::paths::run_mode() == crate::paths::RunMode::Installed {
            "welcome_line_1_installed"
        } else {
            "welcome_line_1"
        };
        for k in [line1, "welcome_line_2", "welcome_line_3"] {
            status(ui, true, &self.t(k));
        }
        self.welcome_reminders(ui);
        self.since_block(ui);
        ui.add_space(12.0);
        if let Some(e) = &self.load_error {
            callout(ui, &self.t("welcome_data_error"), e);
        }
        for w in self.data_warnings.iter().chain(&self.ccss_warnings) {
            callout(ui, &self.t("welcome_data_warning"), w);
        }
        if crate::paths::argyll_bin().is_none() {
            // A development checkout or a stick made without tools: one button fetches the pinned, checked build.
            callout(
                ui,
                &self.t("welcome_kit_missing"),
                &self.t("welcome_kit_missing_fix"),
            );
            let getting = self.busy == Some(Job::GetTools);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, &self.t("btn_get_tools"), !getting && !self.is_busy())
                    .clicked()
                {
                    self.tools_error = None;
                    self.spawn(Request::GetTools);
                }
                if getting {
                    ui.spinner();
                    quiet(ui, &self.t("welcome_getting_tools"));
                }
            });
            if let Some(e) = &self.tools_error {
                callout(ui, &self.t("welcome_tools_download_failed"), e);
            }
        } else if let Some(e) = &self.argyll_error {
            callout(ui, &self.t("welcome_tools_error"), e);
        }
        if let Some((_, crate::paths::ArgyllOrigin::Path)) = crate::paths::argyll_found() {
            meta(ui, &self.t("welcome_tools_path"));
        }
        if !self.detected && self.argyll_error.is_none() {
            quiet(ui, &self.t("welcome_checking"));
        }
    }

    fn s_plug_in(&mut self, ui: &mut Ui) {
        self.head(ui, "plug_in");
        if let Some((_, text)) = self.instruments.first() {
            status(
                ui,
                true,
                &self.tf("plug_in_found", &[("name", instrument_label(text))]),
            );
        } else {
            let waited = self.instrument_since.elapsed().as_secs();
            ui.horizontal(|ui| {
                ui.spinner();
                body(ui, &self.t("plug_in_looking"));
            });
            if waited > 20 {
                callout(
                    ui,
                    &self.t("plug_in_not_found"),
                    &self.t("plug_in_not_found_fix"),
                );
            }
        }
    }

    fn warmup_minutes(&self) -> u32 {
        let techs: Vec<Option<String>> =
            (0..self.displays.len()).map(|i| self.tech_of(i)).collect();
        if techs.is_empty() {
            return self.pipe.warmup_default_minutes;
        }
        techs
            .iter()
            .map(|t| self.pipe.warmup_for(t.as_deref()))
            .max()
            .unwrap_or(self.pipe.warmup_default_minutes)
            .max(self.mac_warmup_floor())
    }

    fn s_room(&mut self, ui: &mut Ui) {
        self.head(ui, "room");
        let mins = self.warmup_minutes();
        let total = Duration::from_secs(u64::from(mins) * 60);
        ui.horizontal(|ui| {
            body(
                ui,
                &self.tf("room_warmup", &[("minutes", mins.to_string())]),
            );
        });
        match self.room.warmup_started {
            Some(t) if t.elapsed() < total => {
                let left = total - t.elapsed();
                status(
                    ui,
                    false,
                    &self.tf(
                        "room_warmup_left",
                        &[(
                            "time",
                            format!("{}:{:02}", left.as_secs() / 60, left.as_secs() % 60),
                        )],
                    ),
                );
                theme::progress_bar(
                    ui,
                    "warmup",
                    t.elapsed().as_secs_f32() / total.as_secs_f32(),
                );
            }
            Some(_) => status(ui, true, &self.t("room_warmup_done")),
            None if self.room.warmup_skipped => status(ui, true, &self.t("room_warmup_skipped")),
            None => {
                ui.horizontal(|ui| {
                    if theme::secondary_button(
                        ui,
                        &self.tf("room_warmup_start", &[("minutes", mins.to_string())]),
                        true,
                    )
                    .clicked()
                    {
                        self.room.warmup_started = Some(Instant::now());
                    }
                    if theme::text_button(ui, &self.t("room_warmup_skip")).clicked() {
                        self.room.warmup_skipped = true;
                    }
                });
            }
        }
        ui.add_space(8.0);
        hairline(ui);
        let k = |s: &App, key: &str| s.t(key);
        let (a, b) = (k(self, "room_dim"), k(self, "room_dim_desc"));
        tick_row(ui, &mut self.room.dimmed, &a, &b);
        if cfg!(target_os = "macos") {
            let (l1, l2, l3) = (
                k(self, "room_true_tone"),
                k(self, "room_night_shift"),
                k(self, "room_auto_brightness"),
            );
            tick_row(ui, &mut self.room.true_tone_off, &l1, "");
            tick_row(ui, &mut self.room.night_shift_off, &l2, "");
            tick_row(ui, &mut self.room.auto_brightness_off, &l3, "");
            if theme::secondary_button(ui, &self.t("btn_open_displays_settings"), true).clicked() {
                let _ = sys::open_settings(sys::Settings::Displays);
            }
            self.mac_prechecks(ui);
        } else {
            let l = k(self, "room_night_light");
            tick_row(ui, &mut self.room.night_off, &l, "");
            if theme::secondary_button(ui, &self.t("btn_open_display_settings"), true).clicked() {
                let _ = sys::open_settings(sys::Settings::NightLight);
            }
        }
        ui.add_space(8.0);
        status(ui, true, &self.t("room_awake"));
        ui.add_space(8.0);
        meta(ui, &self.t("room_skip_note"));
    }

    fn s_goal(&mut self, ui: &mut Ui) {
        self.head(ui, "goal");
        for (id, key) in [
            ("accurate", "goal_accurate"),
            ("match", "goal_match"),
            ("best", "goal_best"),
        ] {
            let sel = self.goal.as_deref() == Some(id);
            if choice_row(ui, sel, &self.t(key), &self.t(&format!("{key}_desc"))).clicked() {
                self.goal = Some(id.to_string());
            }
        }
    }

    fn s_screens(&mut self, ui: &mut Ui) {
        self.head(ui, "screens");
        if self.displays.is_empty() {
            callout(ui, &self.t("screens_none"), "");
            if theme::secondary_button(ui, &self.t("btn_look_again"), !self.is_busy()).clicked() {
                self.spawn(Request::Detect);
            }
            return;
        }
        for i in 0..self.displays.len() {
            let d = self.displays[i].d.clone();
            let desc = if d.built_in {
                self.t("screens_built_in")
            } else {
                let size = inches(&d).map_or(String::new(), |n| format!("{n:.0} inch, "));
                format!("{size}{} x {}", d.width, d.height)
            };
            let mut t = self.displays[i].ticked;
            let label = format!("{}   {}", i + 1, self.displays[i].friendly);
            if self.displays[i].argyll_no.is_none() {
                // The measuring tool did not list this screen at the same place: measuring it could hit another one.
                self.displays[i].ticked = false;
                body(ui, &label);
                callout(
                    ui,
                    &self.t("screens_unmatched"),
                    &self.t("screens_unmatched_fix"),
                );
                continue;
            }
            if tick_row(ui, &mut t, &label, &desc).changed() {
                self.displays[i].ticked = t;
            }
            if self.curve_only(i) {
                ui.indent(("small", i), |ui| {
                    callout(
                        ui,
                        &self.t("small_curve_only"),
                        &self.t("small_curve_only_why"),
                    );
                });
            }
            ui.indent(("warn", i), |ui| {
                if d.refresh_low() {
                    callout(
                        ui,
                        &self.tf(
                            "warn_refresh_row",
                            &[
                                ("now", format!("{:.0}", d.refresh_hz)),
                                ("best", format!("{:.0}", d.max_refresh_hz)),
                            ],
                        ),
                        "",
                    );
                    if cfg!(windows)
                        && theme::secondary_button(
                            ui,
                            &self.tf(
                                "btn_set_refresh",
                                &[("hz", format!("{:.0}", d.max_refresh_hz))],
                            ),
                            !self.is_busy(),
                        )
                        .clicked()
                    {
                        // Through the safe-change engine: checked, read back and logged like any other change.
                        self.fix(i, Fix::Refresh(d.max_refresh_hz.round() as u32));
                    }
                }
                if d.hdr.as_ref().is_some_and(|h| h.enabled) {
                    callout(ui, &self.t("warn_hdr_row"), "");
                    // Windows: the program switches it off itself; elsewhere the system's own settings open.
                    if cfg!(windows) {
                        if theme::secondary_button(ui, &self.t("btn_hdr_off"), !self.is_busy())
                            .clicked()
                        {
                            self.switch_hdr(i, false);
                        }
                    } else if theme::secondary_button(
                        ui,
                        &self.t("btn_open_displays_settings"),
                        true,
                    )
                    .clicked()
                    {
                        let _ = sys::open_settings(sys::Settings::Displays);
                    }
                }
                if let Some(m) = self.monitor_of(i) {
                    for (flag, key) in [
                        (m.traps.oled_dims_static, "warn_oled_dims_static"),
                        (m.traps.local_dimming, "warn_local_dimming"),
                        (m.traps.needs_gamut_clamp, "warn_needs_gamut_clamp"),
                    ] {
                        if flag {
                            quiet(ui, &self.t(key));
                        }
                    }
                }
                let note = if d.built_in {
                    "screens_keys_brightness"
                } else {
                    "screens_menu_brightness"
                };
                meta(ui, &self.t(note));
            });
            ui.add_space(4.0);
        }
        self.batch_row(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if theme::secondary_button(ui, &self.t("btn_show_numbers"), true).clicked() {
                let until = Instant::now() + Duration::from_secs(4);
                for i in 0..self.displays.len() {
                    self.overlays.push(Overlay {
                        idx: i,
                        kind: OverlayKind::Number,
                        until: Some(until),
                    });
                }
            }
            if theme::text_button(ui, &self.t("btn_look_again")).clicked() && !self.is_busy() {
                self.spawn(Request::Detect);
            }
        });
    }

    // Target and matching.

    fn s_target(&mut self, ui: &mut Ui) {
        self.head(ui, "target");
        // With the colorimeter's diffuser the room is measured and the list is only there to change the answer.
        let show_list = if self.ambient_available() {
            self.ambient_block(ui);
            ui.add_space(8.0);
            self.comfort.by_hand
        } else {
            true
        };
        let list: Vec<(String, String, String)> = if show_list {
            self.targets
                .iter()
                .map(|(k, t)| (k.clone(), t.title.clone(), t.note.clone()))
                .collect()
        } else {
            Vec::new()
        };
        for (k, name, note) in list {
            let nits = self
                .targets
                .iter()
                .find(|(x, _)| *x == k)
                .and_then(|(_, t)| t.nits);
            let desc = match nits {
                Some(n) => format!(
                    "{note} {}",
                    self.tf("target_nits", &[("n", format!("{n:.0}"))])
                ),
                None => note,
            };
            if choice_row(ui, self.target_key == k, &name, &desc).clicked() {
                self.target_key = k;
            }
        }
        ui.add_space(8.0);
        if theme::disclosure(ui, self.more_open, &self.t("target_more")).clicked() {
            self.more_open = !self.more_open;
        }
        if self.more_open {
            let l = self.t("target_keep_brightness");
            tick_row(ui, &mut self.keep_brightness, &l, "");
            for (g, key) in [
                (None, "target_curve_own"),
                (Some(2.2), "target_curve_22"),
                (Some(2.4), "target_curve_24"),
            ] {
                if choice_row(ui, self.gamma_pick == g, &self.t(key), "").clicked() {
                    self.gamma_pick = g;
                }
            }
            meta(ui, &self.t("target_white_note"));
        }
    }

    fn s_ref_pick(&mut self, ui: &mut Ui) {
        self.head(ui, "ref_pick");
        for i in 0..self.displays.len() {
            if !self.displays[i].ticked {
                continue;
            }
            let sel = self.reference.idx == Some(i)
                && !self.reference.unconnected
                && self.reference.saved.is_none();
            if choice_row(
                ui,
                sel,
                &format!("{}   {}", i + 1, self.displays[i].friendly),
                "",
            )
            .clicked()
            {
                self.reference.idx = Some(i);
                self.reference.unconnected = false;
                self.reference.saved = None;
                self.reference.reading = None;
                self.reference.analysis = None;
                self.reference.kind = self.kind_for(i);
            }
        }
        self.saved_reference_rows(ui);
        if choice_row(
            ui,
            self.reference.unconnected,
            &self.t("ref_other_device"),
            &self.t("ref_other_device_desc"),
        )
        .clicked()
        {
            self.reference.unconnected = true;
            self.reference.idx = None;
            self.reference.saved = None;
            self.reference.reading = None;
            self.reference.analysis = None;
        }
        if self.reference.saved.is_some() {
            meta(ui, &self.t("ref_saved_note"));
        }
        if let Some(i) = self.ref_needs_calibrating() {
            let name = self.name_of(i);
            callout(
                ui,
                &self.tf("ref_not_calibrated", &[("name", name)]),
                &self.t("ref_not_calibrated_why"),
            );
        }
        if self.reference.idx.is_some() || self.reference.unconnected {
            section(ui, &self.t("ref_kind_title"));
            for k in 0..self.kinds.len() {
                let label = self.t(&self.kinds[k].label_key);
                let has = data_has_ccss(self, &self.kinds[k].tech);
                let desc = if has {
                    String::new()
                } else {
                    self.t("ref_kind_no_correction")
                };
                if choice_row(ui, self.reference.kind == Some(k), &label, &desc).clicked() {
                    self.reference.kind = Some(k);
                }
            }
        }
    }

    /// The kind of reference screen for a connected one, from its data file or its EDID maker.
    fn kind_for(&self, i: usize) -> Option<usize> {
        let tech = self.tech_of(i)?;
        self.kinds.iter().position(|k| k.tech == tech)
    }

    fn s_ref_measure(&mut self, ui: &mut Ui) {
        let saved = self.reference.saved.and_then(|i| self.refs.get(i)).cloned();
        let name = match (&saved, self.reference.idx) {
            (Some(r), _) => r.name.clone(),
            (None, Some(i)) if !self.reference.unconnected => self.name_of(i),
            _ => self.t("ref_other_device"),
        };
        if saved.is_some() {
            title(ui, &self.tf("ref_saved_title", &[("name", name)]));
            body(ui, &self.t("ref_saved_body"));
        } else {
            let key = if self.reference.unconnected || self.reference.idx.is_none() {
                "ref_measure_title_other"
            } else {
                "ref_measure_title"
            };
            title(ui, &self.tf(key, &[("name", name)]));
            if self.reference.unconnected {
                body(ui, &self.t("ref_measure_body_other"));
            } else {
                body(ui, &self.t("ref_measure_body"));
            }
        }
        ui.add_space(16.0);
        if self.busy == Some(Job::Quick) || self.busy == Some(Job::Read) {
            self.progress_inline(ui, "ref_progress");
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
        if let Some(r) = self.reference.reading {
            value_row(
                ui,
                &self.t("row_white"),
                &format!("{:.0} K", crate::solve::cct(r.xy)),
                &self.white_words(r.duv, r.uv[1]),
            );
            value_row(
                ui,
                &self.t("row_brightness"),
                &format!("{:.0} nits", r.nits),
                "",
            );
            if let Some(a) = &self.reference.analysis {
                value_row(
                    ui,
                    &self.t("row_tone"),
                    &format!("gamma {:.2}", a.gamma_avg),
                    &self.t(if (a.gamma_avg - 2.2).abs() < 0.1 {
                        "tone_close"
                    } else {
                        "tone_differs"
                    }),
                );
                if let Some(p) = a.srgb_area_pct {
                    value_row(ui, &self.t("row_range"), &format!("{p:.0}%"), "");
                }
            } else if let Some(r) = &saved {
                value_row(
                    ui,
                    &self.t("row_tone"),
                    &super::extras::curve_words(r),
                    &self.tf(
                        "ref_saved_measured",
                        &[("date", r.measured.clone()), ("what", r.correction_label())],
                    ),
                );
                if let Some(p) = r.range_pct {
                    value_row(ui, &self.t("row_range"), &format!("{p:.0}%"), "");
                }
            } else {
                meta(ui, &self.t("ref_tone_assumed"));
            }
        }
    }

    pub(super) fn error_text(&self) -> Option<String> {
        self.pos
            .display
            .and_then(|i| self.displays.get(i))
            .and_then(|d| d.error.clone())
    }

    fn s_quick_check(&mut self, ui: &mut Ui) {
        self.head_named(ui, "quick_check");
        if self.busy == Some(Job::Quick) {
            self.progress_inline(ui, "check_progress");
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
        if let Some(a) = self
            .pos
            .display
            .and_then(|i| self.displays[i].before.clone())
        {
            status(ui, true, &self.t("quick_done"));
            value_row(
                ui,
                &self.t("row_white"),
                &format!("{:.0} K", a.cct_k),
                &self.white_words(a.duv, a.white_uv[1]),
            );
            value_row(
                ui,
                &self.t("row_brightness"),
                &format!("{:.0} nits", a.white_nits),
                "",
            );
        }
    }

    fn s_best_pick(&mut self, ui: &mut Ui) {
        let Some((first, _, _)) = self.best.first().cloned() else {
            self.head(ui, "best_pick_none");
            return;
        };
        let chosen = self.reference.idx.unwrap_or(first);
        title(
            ui,
            &self.tf("best_pick_title", &[("name", self.name_of(chosen))]),
        );
        if let Some((_, _, why)) = self.best.iter().find(|(i, _, _)| *i == chosen) {
            for (key, vars) in why.clone() {
                body(
                    ui,
                    &self.tf(
                        key,
                        &vars
                            .iter()
                            .map(|(k, v)| (*k, v.clone()))
                            .collect::<Vec<_>>(),
                    ),
                );
            }
        }
        ui.add_space(8.0);
        let rows: Vec<(usize, f64)> = self.best.iter().map(|(i, s, _)| (*i, *s)).collect();
        for (i, s) in rows {
            let label = format!(
                "{}   {}",
                self.name_of(i),
                format_args!("{:.0}%", s * 100.0)
            );
            if self.best_choosing {
                if choice_row(ui, chosen == i, &label, "").clicked() {
                    self.reference.idx = Some(i);
                }
            } else {
                value_row(ui, &self.name_of(i), &format!("{:.0}%", s * 100.0), "");
            }
        }
        ui.add_space(8.0);
        let known: Vec<_> = data::known_for(
            &self.known,
            self.monitor_of(chosen),
            &self.displays[chosen].d.name,
        )
        .into_iter()
        .map(|k| (k.model.clone(), k.source.clone()))
        .collect();
        if !known.is_empty() {
            if theme::text_button(ui, &self.t("best_where")).clicked() {
                self.where_open = !self.where_open;
            }
            if self.where_open {
                for (m, s) in known {
                    meta(ui, &format!("{m}: {s}"));
                }
            }
        }
    }

    fn s_ref_limits(&mut self, ui: &mut Ui) {
        self.head_named(ui, "ref_limits");
        let Some(i) = self.pos.display else {
            return;
        };
        let saved = self.reference.saved.and_then(|k| self.refs.get(k)).cloned();
        let goal = match (&saved, &self.reference.analysis) {
            (Some(r), _) => matching::Goal {
                white_nits: r.nits,
                range_pct: r.range_pct,
                gamma: r.gamma.unwrap_or(2.2),
            },
            (None, Some(a)) => matching::Goal {
                white_nits: a.white_nits,
                range_pct: a.srgb_area_pct,
                gamma: self.goal_for(i).gamma(),
            },
            _ => {
                quiet(ui, &self.t("ref_limits_unknown"));
                return;
            }
        };
        let Some(b) = self.displays[i].before.clone() else {
            quiet(ui, &self.t("ref_limits_unknown"));
            return;
        };
        let max = self.displays[i]
            .ddc
            .as_ref()
            .and_then(|d| d.brightness)
            .map_or(b.white_nits, |v| {
                b.white_nits * f64::from(v.max) / f64::from(v.cur.max(1))
            });
        for m in self.match_rows(i, goal, max, b.srgb_area_pct) {
            let key = m
                .note
                .clone()
                .unwrap_or_else(|| format!("match_{}_{}", m.what, if m.ok { "ok" } else { "no" }));
            let vars: Vec<(&str, String)> = m.vars.iter().map(|(k, v)| (*k, v.clone())).collect();
            status(ui, m.ok, &self.t(&format!("match_{}", m.what)));
            quiet(ui, &self.tf(&key, &vars));
            ui.add_space(6.0);
            if !m.ok {
                let line = self.tf(&key, &vars);
                let d = &mut self.displays[i];
                if !d.notes.contains(&line) {
                    d.notes.push(line);
                }
            }
        }
        if let Some(r) = &saved {
            for l in r.limits(&self.observers, &self.observer_id, &self.correction_name(i)) {
                quiet(ui, &self.t(l.key()));
            }
            self.displays[i].matched_to = Some(r.name.clone());
        } else if let Some(rn) = self.ref_connected() {
            let n = self.name_of(rn);
            self.displays[i].matched_to = Some(n);
        }
    }

    // Per screen.

    fn s_monitor_setup(&mut self, ui: &mut Ui) {
        self.head_named(ui, "monitor_setup");
        let Some(i) = self.pos.display else { return };
        let d = &self.displays[i];
        if d.setup_error {
            callout(
                ui,
                &self.t("setup_failed"),
                d.error.as_deref().unwrap_or_default(),
            );
        } else if !d.setup_done {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("setup_saving"));
            });
        } else if let Some(info) = d.ddc.clone() {
            match info.unavailable {
                None => status(
                    ui,
                    true,
                    &self.tf("setup_saved", &[("n", info.saved.to_string())]),
                ),
                Some(k) => {
                    quiet(ui, &self.t(k));
                    if let Some(why) = &info.detail {
                        meta(ui, why);
                    }
                }
            }
        }
        ui.add_space(8.0);
        let steps: Vec<String> = match self.monitor_of(i) {
            Some(m) => m.osd_steps_by_hand.iter().map(|k| self.t(k)).collect(),
            None => data::generic_monitor()
                .osd_steps_by_hand
                .iter()
                .map(|k| self.t(k))
                .collect(),
        };
        for (n, s) in steps.iter().enumerate() {
            ui.horizontal_top(|ui| {
                ui.label(
                    egui::RichText::new(format!("{}.", n + 1))
                        .size(theme::ty().body)
                        .semibold(),
                );
                ui.add(egui::Label::new(egui::RichText::new(s).size(theme::ty().body)).wrap());
            });
        }
        if self.monitor_of(i).is_some_and(|m| m.traps.oled_dims_static) {
            callout(
                ui,
                &self.t("warn_oled_dims_static"),
                &self.t("setup_oled_back"),
            );
        }
        if self.monitor_of(i).is_none() {
            section(ui, &self.t("setup_kind_title"));
            quiet(ui, &self.t("setup_kind_body"));
            let techs: Vec<String> = self.panels.keys().cloned().collect();
            for tech in techs {
                let note = self
                    .panels
                    .get(&tech)
                    .map(|p| p.note.clone())
                    .unwrap_or_default();
                let sel = self.displays[i].tech.as_deref() == Some(tech.as_str());
                if choice_row(ui, sel, &note, "").clicked() {
                    self.displays[i].tech = Some(tech);
                }
            }
            if self.displays[i].tech.is_none() {
                meta(ui, &self.t("setup_no_correction"));
            }
        }
    }

    fn s_hang(&mut self, ui: &mut Ui) {
        self.head_named(ui, "hang");
        let laptop = self
            .pos
            .display
            .is_some_and(|i| self.displays[i].d.built_in);
        for n in 1..=4 {
            let key = if n == 3 && laptop {
                "hang_3_laptop".to_string()
            } else {
                format!("hang_{n}")
            };
            ui.horizontal_top(|ui| {
                ui.label(
                    egui::RichText::new(format!("{n}."))
                        .size(theme::ty().body)
                        .semibold(),
                );
                ui.add(
                    egui::Label::new(egui::RichText::new(self.t(&key)).size(theme::ty().body))
                        .wrap(),
                );
            });
        }
        ui.add_space(12.0);
        if self.is_busy() {
            let expected = crate::measuring::config().ok().map(|c| {
                let patches =
                    crate::jobs::patch_count(&crate::data::patches("verify")).unwrap_or(87);
                c.expected_s(false, patches)
            });
            self.busy_line(ui, &self.t("hang_checking"), expected);
        }
        if let Some(e) = self.error_text() {
            callout(ui, &self.t("hang_error"), &e);
        }
        if let Some(i) = self.pos.display
            && self.ccss_of(i).is_none()
        {
            callout(ui, &self.t("hang_no_correction"), "");
        }
    }

    fn s_dimming(&mut self, ui: &mut Ui) {
        self.head_named(ui, "dimming_check");
        let Some(i) = self.pos.display else { return };
        match self.displays[i].dimming {
            Dimming::Running => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    let k = if self.displays[i].black[0].is_none() {
                        "dimming_black_black"
                    } else {
                        "dimming_black_white"
                    };
                    body(ui, &self.t(k));
                });
            }
            Dimming::Passed => status(ui, true, &self.t("dimming_ok")),
            Dimming::Failed => {
                callout(ui, &self.t("dimming_fail"), &self.t("dimming_fail_fix"));
                if let [Some(a), Some(b)] = self.displays[i].black {
                    meta(ui, &format!("{a:.3} / {b:.3} cd/m2"));
                }
            }
            Dimming::Skipped => quiet(ui, &self.t("dimming_skipped")),
            Dimming::Idle => {}
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, "");
        }
    }

    fn s_brightness(&mut self, ui: &mut Ui) {
        self.head_named(ui, "brightness");
        let Some(i) = self.pos.display else { return };
        let goal = self.goal_nits(i);
        let live = self.displays[i].live;
        meta(ui, &self.t("row_brightness"));
        ui.label(
            egui::RichText::new(live.map_or("--".to_string(), |r| format!("{:.0}", r.nits)))
                .size(theme::ty().figure)
                .semibold(),
        );
        if let Some(g) = goal {
            let band = self.pipe.brightness_band_pct;
            quiet(
                ui,
                &self.tf(
                    "brightness_aim",
                    &[
                        ("lo", format!("{:.0}", g * (1.0 - band / 100.0))),
                        ("hi", format!("{:.0}", g * (1.0 + band / 100.0))),
                    ],
                ),
            );
            theme::gauge(
                ui,
                "gauge",
                live.map_or(g, |r| r.nits),
                g,
                band,
                [
                    &self.t("gauge_dim"),
                    &self.t("gauge_good"),
                    &self.t("gauge_bright"),
                ],
            );
            if live.is_some_and(|r| (r.nits - g).abs() <= g * band / 100.0) {
                status(ui, true, &self.t("brightness_good"));
            }
        } else {
            quiet(ui, &self.t("brightness_keep"));
        }
        ui.add_space(8.0);
        quiet(ui, &self.t("brightness_what"));
        ui.add_space(12.0);
        let ddc_ok = self.displays[i]
            .ddc
            .as_ref()
            .is_some_and(|d| d.has_code(0x10));
        if self.displays[i].d.built_in {
            body(ui, &self.t("brightness_keys"));
        } else if ddc_ok && goal.is_some() {
            if theme::primary_button(ui, &self.t("btn_set_for_me"), !self.is_busy()).clicked() {
                self.auto_read = false;
                let unit = self.unit(i);
                let pipe = self.pipe.clone();
                self.spawn(Request::Brightness {
                    unit,
                    nits: goal.unwrap_or(120.0),
                    pipe,
                });
            }
        } else {
            body(ui, &self.t("brightness_by_hand"));
        }
        if self.busy == Some(Job::Brightness) {
            self.busy_line(ui, &self.t("adjusting"), None);
        }
        if self.displays[i].brightness_reached == Some(false) {
            callout(ui, &self.t("brightness_cannot"), "");
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, &self.t("ddc_refused_by_hand"));
        }
    }

    fn s_white(&mut self, ui: &mut Ui) {
        self.head_named(ui, "white");
        let Some(i) = self.pos.display else { return };
        let goal = self.goal_for(i);
        let goal_uv = {
            let [x, y] = goal.white_xy;
            let d = -2.0 * x + 12.0 * y + 3.0;
            [4.0 * x / d, 9.0 * y / d]
        };
        let d = &self.displays[i];
        ui.vertical_centered(|ui| {
            theme::white_target(
                ui,
                240.0,
                goal_uv,
                d.live.map(|r| r.uv),
                &d.trail,
                self.pipe.white_goal_duv,
            );
        });
        if let Some(r) = d.live {
            let words = self.white_words_to(r.uv, goal_uv);
            ui.vertical_centered(|ui| body(ui, &words));
        }
        ui.add_space(12.0);
        if theme::primary_button(ui, &self.t("btn_set_for_me"), !self.is_busy()).clicked() {
            self.auto_read = false;
            let unit = self.unit(i);
            let pipe = self.pipe.clone();
            self.spawn(Request::White {
                unit,
                pipe,
                goal_xy: goal.white_xy,
            });
        }
        if self.busy == Some(Job::White) {
            let words = self.tf(
                "white_round",
                &[
                    ("n", (self.busy_reads + 1).to_string()),
                    ("max", self.pipe.white_rounds.to_string()),
                ],
            );
            self.busy_line(ui, &words, None);
        }
        match self.displays[i].white_reached {
            Some(true) => status(ui, true, &self.t("white_done")),
            Some(false) => quiet(ui, &self.t("white_close")),
            None => {}
        }
        if let Some(e) = self.error_text() {
            callout(ui, &e, &self.t("ddc_refused_by_hand"));
        }
    }

    /// "A little too blue" and so on, from the white's distance and side of the goal.
    /// The same, measured against a goal white (the trusted screen's, when matching).
    pub(super) fn white_words_to(&self, uv: [f64; 2], goal_uv: [f64; 2]) -> String {
        let duv = crate::solve::uv_distance(uv, goal_uv);
        if duv <= self.pipe.white_goal_duv {
            self.t("white_on_target")
        } else if uv[1] < goal_uv[1] {
            self.t(if duv > 0.008 {
                "white_too_blue"
            } else {
                "white_little_blue"
            })
        } else {
            self.t(if duv > 0.008 {
                "white_too_warm"
            } else {
                "white_little_warm"
            })
        }
    }

    pub(super) fn white_words(&self, duv: f64, v: f64) -> String {
        if duv <= self.pipe.white_goal_duv {
            self.t("white_on_target")
        } else if v < crate::solve::D65_UV[1] {
            self.t(if duv > 0.008 {
                "white_too_blue"
            } else {
                "white_little_blue"
            })
        } else {
            self.t(if duv > 0.008 {
                "white_too_warm"
            } else {
                "white_little_warm"
            })
        }
    }

    /// One quiet line while a job runs: a small spinner, what is happening, and the time left when the job's length
    /// is known (with a bar that moves), else the time so far.
    pub(super) fn busy_line(&self, ui: &mut Ui, words: &str, expected_s: Option<f64>) {
        let secs = self.busy_since.map_or(0.0, |t| t.elapsed().as_secs_f64());
        let time = match expected_s {
            Some(e) if e > secs + 30.0 => {
                let mins = ((e - secs) / 60.0).ceil().max(1.0) as u32;
                self.t("meas_left").replace("{n}", &mins.to_string())
            }
            Some(_) => self.t("busy_almost"),
            None => {
                let s = secs as u64;
                self.tf(
                    "busy_elapsed",
                    &[("time", format!("{}:{:02}", s / 60, s % 60))],
                )
            }
        };
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(14.0));
            quiet(ui, &format!("{words}  {time}"));
        });
        if let Some(e) = expected_s.filter(|e| *e > 0.0) {
            theme::progress_bar(ui, "busy_line", (secs / e).min(0.97) as f32);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }

    pub(super) fn progress_inline(&self, ui: &mut Ui, id: &str) {
        let f = self.progress.as_ref().map_or(0.0, |p| p.fraction);
        let stage = self
            .progress
            .as_ref()
            .map(|p| self.t(&p.stage))
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.spinner();
            quiet(ui, &stage);
        });
        theme::progress_bar(ui, id, f);
    }

    fn s_progress(&mut self, ui: &mut Ui, step: &str) {
        self.head_named(ui, step);
        let Some(i) = self.pos.display else { return };
        if let Some(e) = self.displays[i].error.clone() {
            callout(ui, &self.t(&format!("{step}_error")), &e);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, &self.t("btn_try_again"), !self.is_busy()).clicked() {
                    self.displays[i].error = None;
                    self.displays[i].profile = if step == "verify" {
                        self.displays[i].profile.clone()
                    } else {
                        None
                    };
                    self.go(Pos::new(step, Some(i)));
                }
                if theme::secondary_button(ui, &self.t("btn_back"), true).clicked() {
                    self.displays[i].error = None;
                    self.back();
                }
            });
            return;
        }
        let p = self.progress.clone().unwrap_or_default();
        let left = (f64::from(self.pipe.minutes_per_calibration) * f64::from(1.0 - p.fraction))
            .ceil() as u32;
        if step == "measure" {
            quiet(
                ui,
                &self.tf("measure_left", &[("min", left.max(1).to_string())]),
            );
        }
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(self.tf("measure_count", &[("n", p.readings.to_string())]))
                .size(theme::ty().metric),
        );
        ui.horizontal(|ui| {
            theme::progress_bar(ui, "run_progress", p.fraction);
        });
        ui.label(format!("{:.0}%", p.fraction * 100.0));
        ui.add_space(16.0);
        if step == "measure" {
            let stages = ["stage_white", "stage_tone", "stage_colours", "stage_saving"];
            let now = stages.iter().position(|s| *s == p.stage).unwrap_or(0);
            for (n, s) in stages.iter().enumerate() {
                let txt = self.t(s);
                let pal = theme::palette_of(ui);
                ui.horizontal(|ui| {
                    if n < now {
                        theme::icon(ui, theme::Icon::Tick, pal.text3);
                    } else {
                        ui.add_space(20.0 + ui.spacing().item_spacing.x);
                    }
                    if n == now {
                        body(ui, &txt);
                    } else {
                        quiet(ui, &txt);
                    }
                });
            }
        } else if !p.stage.is_empty() {
            quiet(ui, &self.t(&p.stage));
        }
        if !p.note.is_empty() {
            ui.add_space(8.0);
            meta(ui, &p.note);
        }
    }

    // The finished screens.

    fn s_done(&mut self, ui: &mut Ui) {
        let Some(i) = self.pos.display else { return };
        title(
            ui,
            &self.tf("screen_done_title", &[("name", self.name_of(i))]),
        );
        let Some(a) = self.displays[i].after.clone() else {
            quiet(ui, &self.t("done_nothing"));
            return;
        };
        let goal = self.goal_for(i);
        let verdict = self
            .pipe
            .verdict(self.goal_distance(i, &a), self.tone_error(i, &a))
            .to_string();
        ui.label(
            egui::RichText::new(self.t(&format!("verdict_{verdict}")))
                .size(theme::ty().section)
                .semibold(),
        );
        ui.add_space(8.0);
        let goal_uv = {
            let [x, y] = goal.white_xy;
            let d = -2.0 * x + 12.0 * y + 3.0;
            [4.0 * x / d, 9.0 * y / d]
        };
        ui.vertical_centered(|ui| {
            theme::white_target(
                ui,
                160.0,
                goal_uv,
                Some(a.white_uv),
                &[],
                self.pipe.white_goal_duv,
            )
        });
        value_row(
            ui,
            &self.t("row_white"),
            &format!("{:.0} K", a.cct_k),
            &self.white_words_to(a.white_uv, goal_uv),
        );
        let aim = goal.nits.map_or(String::new(), |n| {
            self.tf("done_aim", &[("n", format!("{n:.0}"))])
        });
        value_row(
            ui,
            &self.t("row_brightness"),
            &format!("{:.0} nits", a.white_nits),
            &aim,
        );
        value_row(
            ui,
            &self.t("row_tone"),
            &format!("gamma {:.2}", a.gamma_avg),
            &self.tf("done_tone_aim", &[("g", format!("{:.2}", goal.gamma()))]),
        );
        if let Some(p) = a.srgb_area_pct {
            value_row(ui, &self.t("row_range"), &format!("{p:.0}%"), "");
        }
        if let Some(c) = a.contrast {
            value_row(ui, &self.t("row_contrast"), &format!("{c:.0}:1"), "");
        } else {
            value_row(
                ui,
                &self.t("row_contrast"),
                &self.t("contrast_infinite"),
                "",
            );
        }
        if let Some(m) = self.displays[i]
            .matched_to
            .clone()
            .or_else(|| self.ref_connected().map(|r| self.name_of(r)))
        {
            value_row(ui, &self.t("row_matched"), &m, "");
        }
        ui.add_space(8.0);
        if self.displays[i].installed {
            status(ui, true, &self.t("done_saved"));
        } else {
            callout(ui, &self.t("note_not_installed"), "");
        }
        if self.displays[i].loader_off && cfg!(windows) {
            callout(
                ui,
                &self.t("loader_needs_admin"),
                &self.t("loader_needs_admin_why"),
            );
            if theme::secondary_button(ui, &self.t("btn_ask_windows"), !self.is_busy()).clicked() {
                // On a worker thread (the prompt waits for the person); the loader's own state decides the result.
                self.spawn(Request::EnableLoader);
            }
            if self.busy == Some(Job::EnableLoader) {
                ui.horizontal(|ui| {
                    ui.spinner();
                    quiet(ui, &self.t("adjusting"));
                });
            }
        }
        self.persist_block(ui, i);
        self.done_extras(ui, i);
    }

    fn s_finish(&mut self, ui: &mut Ui) {
        self.head(ui, "finish");
        for i in 0..self.displays.len() {
            let d = &self.displays[i];
            if !d.finished && d.after.is_none() {
                continue;
            }
            let aim = self.aim(i);
            let profile = d
                .profile
                .as_ref()
                .filter(|_| d.installed)
                .and_then(|p| p.file_stem())
                .map(|s| s.to_string_lossy().into_owned());
            match crate::verdict::shared() {
                Some(cfg) => {
                    let page = crate::verdict::build(
                        cfg,
                        &crate::verdict::Input {
                            before: d.before.as_ref(),
                            after: d.after.as_ref(),
                            aim: &aim,
                            changes: &d.changes,
                            profile: profile.as_deref(),
                            evenness: d.even.summary.as_ref(),
                            gamut: crate::gamut::shared(),
                        },
                    );
                    if self.displays.len() > 1 {
                        section(ui, &d.friendly);
                    }
                    report_summary(ui, cfg, &page);
                }
                None => {
                    let v = d.after.as_ref().map_or("still_off".to_string(), |a| {
                        self.pipe
                            .verdict(self.goal_distance(i, a), self.tone_error(i, a))
                            .to_string()
                    });
                    value_row(
                        ui,
                        &d.friendly,
                        &self.t(&format!("verdict_short_{v}")),
                        d.matched_to.as_deref().unwrap_or(""),
                    );
                }
            }
        }
        ui.add_space(8.0);
        if let Some(p) = self.report_path.clone() {
            ui.horizontal(|ui| {
                body(ui, &self.t("finish_report"));
            });
            meta(ui, &p.display().to_string());
            if theme::secondary_button(ui, &self.t("btn_open_report"), true).clicked() {
                let _ = sys::open_path(&p);
            }
        }
        if cfg!(target_os = "macos") {
            ui.add_space(8.0);
            body(ui, &self.t("finish_mac_back_on"));
            if theme::secondary_button(ui, &self.t("btn_open_displays_settings"), true).clicked() {
                let _ = sys::open_settings(sys::Settings::Displays);
            }
        }
        if self
            .displays
            .iter()
            .enumerate()
            .any(|(i, d)| d.ticked && self.monitor_of(i).is_some_and(|m| m.traps.oled_dims_static))
        {
            body(ui, &self.t("finish_oled_back"));
        }
        ui.add_space(16.0);
        if theme::disclosure(ui, self.undo_open, &self.t("finish_undo")).clicked() {
            self.undo_open = !self.undo_open;
        }
        if self.undo_open {
            for i in 0..self.displays.len() {
                if self.displays[i].run_dir.is_none() {
                    continue;
                }
                section(ui, &self.displays[i].friendly.clone());
                ui.horizontal(|ui| {
                    if theme::secondary_button(ui, &self.t("btn_restore_settings"), !self.is_busy())
                        .clicked()
                    {
                        // Opens the sheet that lists exactly what goes back; it needs a held button to confirm.
                        self.open_undo_what(i, UndoWhat::Settings);
                    }
                    if theme::secondary_button(ui, &self.t("btn_remove_profile"), !self.is_busy())
                        .clicked()
                    {
                        self.open_undo_what(i, UndoWhat::Profile);
                    }
                });
                if theme::text_button(ui, &self.t("wrong_title")).clicked() {
                    self.open_wrong(i);
                }
                for l in self.displays[i].undone.clone() {
                    status(ui, true, &l);
                }
                if let Some(e) = self.displays[i].error.clone() {
                    callout(ui, &self.t("undo_failed"), &e);
                }
            }
        }
    }

    pub(super) fn recover_screen(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.set_max_width(640.0);
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                title(ui, &self.t("recover_title"));
                body(ui, &self.t("recover_body"));
                ui.add_space(12.0);
                // Each screen lists exactly what goes back; putting it back is a separate, held confirm on a sheet.
                let mut review: Option<usize> = None;
                if let Some(items) = &self.recover {
                    for (n, it) in items.iter().enumerate() {
                        match &it.result {
                            None => {
                                section(ui, &it.name);
                                super::changes_ui::sheet_lines(ui, &it.sheet, &|now, back| {
                                    self.tf(
                                        "undo_row",
                                        &[("now", now.to_string()), ("back", back.to_string())],
                                    )
                                });
                                if it.pending.preview.is_some() {
                                    quiet(ui, &self.t("recover_preview"));
                                }
                                if theme::secondary_button(ui, &self.t("recover_review"), true)
                                    .clicked()
                                {
                                    review = Some(n);
                                }
                            }
                            Some(Ok(lines)) => {
                                status(ui, true, &it.name);
                                for l in lines {
                                    quiet(ui, l);
                                }
                            }
                            Some(Err(e)) => callout(ui, &it.name, e),
                        }
                        ui.add_space(8.0);
                    }
                }
                if let Some(n) = review {
                    self.open_recover_sheet(n);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if theme::secondary_button(ui, &self.t("btn_continue"), true).clicked() {
                        self.recover = None;
                    }
                });
            });
        });
    }
}

/// The finish screen's short form of the report: the headline, the score, and one row per stat with its verdict. The
/// same `Page` the HTML report draws, so the window and the file never disagree.
pub(super) fn report_summary(
    ui: &mut Ui,
    cfg: &crate::verdict::Config,
    page: &crate::verdict::Page,
) {
    use crate::verdict::Mark;
    let p = theme::palette_of(ui);
    let t = theme::ty();
    if !page.headline.is_empty() {
        ui.label(
            egui::RichText::new(&page.headline)
                .size(t.section)
                .semibold(),
        );
        ui.add_space(4.0);
    }
    if let Some(after) = page.score_after.or(page.score_before) {
        ui.horizontal(|ui| {
            if let (Some(b), Some(_)) = (page.score_before, page.score_after) {
                ui.label(
                    egui::RichText::new(b.to_string())
                        .size(t.metric)
                        .color(p.text2),
                );
                ui.label(
                    egui::RichText::new("\u{2192}")
                        .size(t.section)
                        .color(p.text2),
                );
            }
            ui.label(
                egui::RichText::new(after.to_string())
                    .size(t.metric)
                    .semibold()
                    .color(p.accent),
            );
            ui.label(
                egui::RichText::new(cfg.word("out_of"))
                    .size(t.body)
                    .color(p.text2),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(&page.score_band)
                    .size(t.body)
                    .semibold(),
            );
            ui.label(
                egui::RichText::new(cfg.word("score"))
                    .size(t.small)
                    .color(p.text2),
            );
        });
        meta(ui, &page.score_explain);
    }
    ui.add_space(8.0);
    for st in &page.stats {
        hairline(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&st.label).size(t.body).semibold());
            let v = match (&st.before, &st.after) {
                (Some(b), Some(a)) => format!("{b}  \u{2192}  {a}"),
                (Some(x), None) | (None, Some(x)) => x.clone(),
                (None, None) => String::new(),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(v).size(t.body));
            });
        });
        match st.mark {
            Mark::Good => status(ui, true, &st.line),
            Mark::Bad => status(ui, false, &st.line),
            Mark::Fair | Mark::Info => theme::marked(ui, theme::Icon::Info, p.text2, &st.line),
        }
        ui.add_space(4.0);
    }
    if !page.did.is_empty() {
        section(ui, &cfg.word("did_title"));
        for l in &page.did {
            status(ui, true, l);
        }
    }
    if !page.cannot.is_empty() {
        section(ui, &cfg.word("cannot_title"));
        for l in &page.cannot {
            quiet(ui, l);
        }
    }
}

fn data_has_ccss(app: &App, tech: &str) -> bool {
    crate::data::ccss_for_tech(tech, &app.panels).is_some()
}
