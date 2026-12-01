//! Screens that say whether a monitor keeps what the kit set: since last time, how each monitor keeps settings, the
//! power test, the measured menu-only settings and the sign-in opt-in. Words are `persist_*`, `stick_*`, `power_*`,
//! `fp_*` and `sign_in_*` in `data/ui/en.toml`.

use super::{
    App,
    comfort::Tool,
    theme::{
        self, body, callout, choice_row, disclosure, meta, quiet, section, status, tick_row,
        value_row,
    },
};
use crate::{
    changes::{Keeper, Kept},
    drift::MonitorState,
    fingerprint,
    jobs::{Fix, Job, Request},
    persist::{self, Resolved, Store, Verdict},
    power_test::{self, Kind, Phase},
    setup_check::{self, Screen},
};
use eframe::egui::Ui;

/// The session state of these screens.
pub struct Stick {
    pub cfg: Option<persist::Config>,
    /// What the power test learned, and the sign-in choice (`Displays/persist.json`).
    pub store: Store,
    /// The last power test reading or verdict of this visit.
    pub test: Option<power_test::Done>,
    /// Which way the person tested (an index into `[power_test] how` of `data/persist.toml`).
    pub how: usize,
    pub details_open: bool,
    pub sign_in_open: bool,
    pub error: Option<String>,
    /// The menu-only settings read by measuring this visit, per screen.
    pub fp: Vec<fingerprint::Done>,
}

impl Stick {
    pub fn load(warn: &mut Vec<String>) -> Stick {
        let cfg = persist::config()
            .inspect_err(|e| warn.push(format!("{e:#}")))
            .ok();
        Stick {
            cfg,
            store: Store::load(),
            test: None,
            how: 0,
            details_open: false,
            sign_in_open: false,
            error: None,
            fp: Vec::new(),
        }
    }
}

fn hint_codes(codes: &[u8]) -> String {
    codes
        .iter()
        .map(|c| format!("0x{c:02X}"))
        .collect::<Vec<_>>()
        .join(", ")
}

impl App {
    /// One screen as the checks and the power test need it (key, name and colour-tool number together).
    pub(super) fn screen_of(&self, i: usize) -> Screen {
        let d = &self.displays[i];
        Screen::new(
            &d.d,
            &d.friendly,
            d.argyll_no,
            self.monitor_of(i),
            &self.naming,
        )
    }

    /// The screens the start-up look, the check and the power test cover: everything but capture devices.
    pub(super) fn kept_screens(&self) -> Vec<Screen> {
        (0..self.displays.len())
            .filter(|i| !crate::data::is_capture_device(&self.displays[*i].d))
            .map(|i| self.screen_of(i))
            .collect()
    }

    /// The place of a screen in the list, found by its key (the monitor's id), never by a number from an older list.
    pub(super) fn screen_index(&self, key: &str) -> Option<usize> {
        if self.shot.is_some() && key.starts_with("example") {
            return Some(0);
        }
        self.displays
            .iter()
            .position(|d| self.naming.screen_key(&d.d) == key)
    }

    /// How this screen's monitor keeps what the kit sets: the data's choice, with what the monitor itself says about
    /// the save command (once its capability list was read) and what the power test learned on this unit.
    pub fn persist_for(&self, i: usize) -> Resolved {
        let (Some(cfg), Some(d)) = (&self.stick.cfg, self.displays.get(i)) else {
            return Resolved::default();
        };
        let (brand, spec) = self
            .monitor_of(i)
            .map(|m| (m.brand.clone(), m.persist.clone()))
            .unwrap_or_default();
        let lists_save = d
            .ddc
            .as_ref()
            .and_then(|x| x.caps.as_ref())
            .map(crate::ddc::Caps::lists_save);
        let key = self.naming.screen_key(&d.d);
        persist::resolve(
            cfg,
            &d.d,
            &brand,
            Some(&spec),
            lists_save,
            self.stick.store.get(&key),
        )
    }

    /// The plain lines of a screen's strategy: what the kit does, what the person may need to do, what the computer
    /// holds, and where the choice comes from.
    pub(super) fn persist_lines(&mut self, ui: &mut Ui, r: &Resolved) {
        let labels: Vec<(String, String)> = self
            .stick
            .cfg
            .as_ref()
            .map(|c| {
                c.strategy
                    .iter()
                    .map(|(k, v)| (k.clone(), v.text_key().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let label_of = |s: &str| labels.iter().find(|(k, _)| k == s).map(|(_, l)| l.clone());
        for s in &r.strategies {
            let Some(key) = label_of(s) else { continue };
            match s.as_str() {
                persist::DDC_SAVE | "auto" => status(ui, true, &self.t(&key)),
                persist::OSD_CONFIRM => {
                    // A guided step in plain words; a monitor's own wording wins over the general one.
                    match &r.osd_note {
                        Some(n) => quiet(ui, n),
                        None => quiet(ui, &self.t(&key)),
                    }
                }
                persist::VENDOR_APP => {
                    if let Some(app) = &r.vendor_app {
                        quiet(ui, &self.tf(&key, &[("app", app.clone())]));
                    }
                }
                persist::OS_SIDE => quiet(ui, &self.t(&key)),
                _ => {}
            }
        }
        if !r.kept_by_monitor.is_empty() {
            quiet(
                ui,
                &self.tf(
                    "persist_menu_kept",
                    &[("items", r.kept_by_monitor.join(", "))],
                ),
            );
        }
        if r.forgets {
            callout(
                ui,
                &self.t("persist_forgets"),
                &self.t("persist_forgets_why"),
            );
        }
        if disclosure(ui, self.stick.details_open, &self.t("persist_details")).clicked() {
            self.stick.details_open = !self.stick.details_open;
        }
        if self.stick.details_open {
            for s in &r.sources {
                meta(ui, s);
            }
            if r.guess {
                meta(ui, &self.t("persist_guess"));
            }
            if let Some(n) = &r.note {
                meta(ui, n);
            }
            if let Some(t) = &r.tested {
                meta(ui, &self.tf("persist_tested", &[("when", t.clone())]));
            }
        }
    }

    /// The done screen's block: what the monitor was told, and how it keeps the settings.
    pub(super) fn persist_block(&mut self, ui: &mut Ui, i: usize) {
        let r = self.persist_for(i);
        if self.displays[i].d.built_in && r.strategies.len() <= 1 {
            return;
        }
        ui.add_space(12.0);
        section(ui, &self.t("persist_title"));
        match self.displays[i].kept.clone() {
            Some(Kept::Saved(_)) => status(ui, true, &self.t("stick_kept_saved")),
            Some(Kept::Unavailable(why)) => callout(ui, &self.t("stick_kept_unavailable"), &why),
            Some(Kept::Failed(why)) => callout(ui, &self.t("stick_kept_failed"), &why),
            Some(Kept::NotNeeded) | None => {}
        }
        self.persist_lines(ui, &r);
    }

    /// What the check found for the monitor itself: settings that are not what the kit left, with one button that puts
    /// them back on one Changes card.
    pub(super) fn monitor_findings(&mut self, ui: &mut Ui, i: usize, s: &setup_check::ScreenRow) {
        match &s.monitor {
            MonitorState::Different(list) => {
                callout(
                    ui,
                    &self.tf("stick_drift_title", &[("name", s.name.clone())]),
                    &self.t("stick_drift_why"),
                );
                for d in list {
                    let key = if d.went_back {
                        "stick_drift_row_back"
                    } else {
                        "stick_drift_row"
                    };
                    quiet(
                        ui,
                        &self.tf(
                            key,
                            &[
                                ("label", d.label.clone()),
                                ("now", d.now.to_string()),
                                ("saved", d.saved.to_string()),
                            ],
                        ),
                    );
                }
                let values: Vec<(u8, u32)> = list.iter().map(|d| (d.code, d.saved)).collect();
                if theme::secondary_button(ui, &self.t("btn_put_settings_back"), !self.is_busy())
                    .clicked()
                {
                    self.fix(i, Fix::PutSettingsBack(values));
                }
            }
            MonitorState::Same(n) => status(
                ui,
                true,
                &self.tf("stick_monitor_same", &[("n", n.to_string())]),
            ),
            MonitorState::Unreadable(why) if s.present => {
                quiet(
                    ui,
                    &self.tf("stick_monitor_unreadable", &[("why", why.clone())]),
                );
            }
            _ => {}
        }
        if !s.hint_codes.is_empty() {
            quiet(
                ui,
                &self.tf("stick_hint", &[("codes", hint_codes(&s.hint_codes))]),
            );
        }
    }

    /// Whether the check found anything to tell on the welcome screen.
    fn since_has_news(&self) -> bool {
        let pending = self
            .stick
            .store
            .screens
            .values()
            .any(|l| l.pending.is_some());
        pending
            || !self.comfort.lines.is_empty()
            || self.comfort.report.as_ref().is_some_and(|r| {
                r.screens.iter().any(|s| {
                    matches!(s.curves, setup_check::Curves::NotLoaded)
                        || s.refresh_low
                        || s.monitor.drifted().is_some()
                        || s.persist.forgets
                })
            })
    }

    /// The welcome screen's "Since last time": only what needs attention, each with its button. Nothing is shown when
    /// all is as the kit left it.
    pub(super) fn since_block(&mut self, ui: &mut Ui) {
        if self.busy == Some(Job::SetupCheck) {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("stick_checking"));
            });
            return;
        }
        if !self.since_has_news() {
            return;
        }
        ui.add_space(12.0);
        section(ui, &self.t("stick_since_title"));
        if self
            .stick
            .store
            .screens
            .values()
            .any(|l| l.pending.is_some())
        {
            callout(
                ui,
                &self.t("stick_pending_test"),
                &self.t("stick_pending_test_why"),
            );
        }
        let rep = self.comfort.report.clone().unwrap_or_default();
        let mut any_forgets = false;
        for s in &rep.screens {
            let Some(i) = self.screen_index(&s.key) else {
                continue;
            };
            let lost = matches!(s.curves, setup_check::Curves::NotLoaded);
            if !(lost || s.refresh_low || s.monitor.drifted().is_some() || s.persist.forgets) {
                continue;
            }
            ui.add_space(8.0);
            quiet(ui, &s.name);
            if lost {
                callout(
                    ui,
                    &self.tf("stick_since_curves", &[("name", s.name.clone())]),
                    &self.t("setup_curves_lost_why"),
                );
                if theme::secondary_button(ui, &self.t("btn_load_again"), !self.is_busy()).clicked()
                {
                    self.fix(i, Fix::Curves);
                }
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
                    &self.t("stick_since_refresh_why"),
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
            }
            self.monitor_findings(ui, i, s);
            if s.persist.forgets {
                callout(
                    ui,
                    &self.t("persist_forgets"),
                    &self.t("persist_forgets_why"),
                );
            }
            any_forgets |= s.persist.forgets;
        }
        if any_forgets {
            self.sign_in_row(ui);
        }
        if let Some(e) = self.comfort.error.clone() {
            callout(ui, &self.t("tool_failed"), &e);
        }
        for l in self.comfort.lines.clone() {
            status(ui, true, &l);
        }
    }

    /// The opt-in: off until the person turns it on, and said plainly (what it does, and what it cannot do).
    pub(super) fn sign_in_row(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        let mut on = self.stick.store.sign_in_restore;
        if tick_row(
            ui,
            &mut on,
            &self.t("sign_in_label"),
            &self.t("sign_in_desc"),
        )
        .changed()
        {
            self.stick.store.sign_in_restore = on;
            // Only the choice is kept (a file of the kit's own); a screenshot run keeps nothing.
            if self.shot.is_none()
                && let Err(e) = self.stick.store.save()
            {
                self.stick.error = Some(format!("{e:#}"));
            }
        }
        if disclosure(ui, self.stick.sign_in_open, &self.t("sign_in_details")).clicked() {
            self.stick.sign_in_open = !self.stick.sign_in_open;
        }
        if self.stick.sign_in_open {
            for k in ["sign_in_what", "sign_in_limits", "sign_in_state"] {
                quiet(ui, &self.t(k));
            }
        }
        if let Some(e) = self.stick.error.clone() {
            callout(ui, &self.t("tool_failed"), &e);
        }
    }

    fn power_start(&mut self, phase: Phase) {
        self.stick.error = None;
        let screens = self.kept_screens();
        self.spawn(Request::PowerTest { screens, phase });
    }

    pub(super) fn on_power_test(&mut self, done: power_test::Done) {
        // The job wrote what it learned: read the file again so the screen shows it.
        self.stick.store = Store::load();
        self.stick.test = Some(done);
    }

    fn power_pending(&self) -> bool {
        self.stick
            .store
            .screens
            .values()
            .any(|l| l.pending.is_some())
    }

    /// The Extras screen's power test and, under it, the menu-only settings read by measuring.
    pub(super) fn power_panel(&mut self, ui: &mut Ui) {
        self.power_steps(ui);
        self.fingerprint_block(ui);
    }

    pub(super) fn on_fingerprint(&mut self, done: fingerprint::Done) {
        self.stick.store = Store::load();
        self.stick.fp.retain(|d| d.key != done.key);
        self.stick.fp.push(done);
    }

    /// `gui --measure-settings N`: measure screen N (as `detect` numbers them) and keep it as the reference.
    pub(super) fn start_measure_run(&mut self, n: usize) {
        match n.checked_sub(1).filter(|i| *i < self.displays.len()) {
            Some(i) if self.displays[i].argyll_no.is_some() && !self.instruments.is_empty() => {
                self.fingerprint_start(i, true);
            }
            _ => {
                self.measure_run = None;
                eprintln!(
                    "screen {n} is not listed by the colour tools, or no colorimeter is plugged in"
                );
                self.ctx
                    .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }

    /// Print what a `--measure-settings` run read, then quit.
    pub(super) fn print_measure_run(&mut self, d: &fingerprint::Done) {
        if self.measure_run.take().is_none() {
            return;
        }
        println!("{}", d.name);
        for (label, value, _) in d.fingerprint.plain_lines(&self.texts) {
            println!("  {label}: {value}");
        }
        let f = &d.fingerprint;
        println!(
            "  raw: primaries {:?}, black {:?}, gamma {:.3}, white {:.0} K, {:.1} cd/m2, window ratio {:.3}",
            f.primaries, f.dimming, f.gamma, f.white_k, f.white_nits, f.window_ratio
        );
        self.ctx
            .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
    }

    fn fingerprint_start(&mut self, i: usize, store: bool) {
        self.stick.error = None;
        let hints = fingerprint::Hints::of(&self.displays[i].d, self.monitor_of(i));
        let unit = self.unit_with_folders(i);
        self.spawn(Request::Fingerprint { unit, hints, store });
    }

    /// Read a screen's menu-only settings with the colorimeter, and say what changed since the last reading.
    fn fingerprint_block(&mut self, ui: &mut Ui) {
        ui.add_space(12.0);
        section(ui, &self.t("fp_title"));
        body(ui, &self.t("fp_body"));
        if self.busy == Some(Job::Fingerprint) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("fp_reading"));
            });
            return;
        }
        if self.instruments.is_empty() {
            quiet(ui, &self.t("fp_no_meter"));
        }
        for i in 0..self.displays.len() {
            if crate::data::is_capture_device(&self.displays[i].d) {
                continue;
            }
            let name = self.displays[i].friendly.clone();
            let key = self.naming.screen_key(&self.displays[i].d);
            let have = self
                .stick
                .store
                .get(&key)
                .is_some_and(|l| l.fingerprint.is_some());
            let can = !self.is_busy() && !self.instruments.is_empty();
            ui.horizontal_wrapped(|ui| {
                let read = self.tf("btn_fp_read", &[("name", name.clone())]);
                if theme::secondary_button(ui, &read, can).clicked() {
                    self.fingerprint_start(i, true);
                }
                if have {
                    let check = self.tf("btn_fp_check", &[("name", name.clone())]);
                    if theme::secondary_button(ui, &check, can).clicked() {
                        self.fingerprint_start(i, false);
                    }
                }
            });
        }
        if let Some(e) = self.stick.error.clone() {
            callout(ui, &self.t("fp_failed"), &e);
        }
        for d in self.stick.fp.clone() {
            ui.add_space(8.0);
            section(ui, &d.name);
            match &d.lost {
                Some(lost) if lost.is_empty() => status(ui, true, &self.t("fp_nothing_lost")),
                Some(lost) => {
                    for l in lost {
                        callout(ui, &l.label, &l.sentence);
                    }
                }
                None => {
                    for (label, value, why) in d.fingerprint.plain_lines(&self.texts) {
                        value_row(ui, &label, &value, &why);
                    }
                }
            }
        }
    }

    fn power_steps(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        section(ui, &self.t("power_title"));
        body(ui, &self.t("power_body"));
        if self.busy == Some(Job::PowerTest) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("power_reading"));
            });
            return;
        }
        if let Some(e) = self.stick.error.clone() {
            callout(ui, &self.t("power_failed"), &e);
        }
        let verdict = self
            .stick
            .test
            .as_ref()
            .is_some_and(|t| matches!(t.phase, Phase::After { .. }));
        if verdict {
            self.power_result(ui);
            ui.add_space(8.0);
            if theme::secondary_button(ui, &self.t("btn_power_again"), !self.is_busy()).clicked() {
                self.stick.test = None;
            }
            return;
        }
        if !self.power_pending() {
            ui.add_space(8.0);
            if theme::primary_button(ui, &self.t("btn_power_start"), !self.is_busy()).clicked() {
                self.power_start(Phase::Before);
            }
            return;
        }
        // The first half is on disk (it also survives a restart of the computer): now the switch-off.
        status(ui, true, &self.t("power_read_done"));
        ui.add_space(8.0);
        for n in 1..=3 {
            quiet(ui, &self.t(&format!("power_step_{n}")));
        }
        ui.add_space(8.0);
        let hows: Vec<String> = self
            .stick
            .cfg
            .as_ref()
            .map(|c| c.power_test.how.clone())
            .unwrap_or_default();
        for (n, h) in hows.iter().enumerate() {
            let key = format!("power_how_{h}");
            if choice_row(
                ui,
                self.stick.how == n,
                &self.t(&key),
                &self.t(&format!("{key}_desc")),
            )
            .clicked()
            {
                self.stick.how = n;
            }
        }
        ui.add_space(8.0);
        if theme::primary_button(ui, &self.t("btn_power_check"), !self.is_busy()).clicked() {
            let how = hows
                .get(self.stick.how)
                .cloned()
                .unwrap_or_else(|| "monitor_off".into());
            self.power_start(Phase::After { how });
        }
    }

    fn power_result(&mut self, ui: &mut Ui) {
        let Some(done) = self.stick.test.clone() else {
            return;
        };
        if let Phase::After { how } = &done.phase {
            meta(ui, &self.t(&format!("power_how_{how}_done")));
        }
        for s in &done.screens {
            ui.add_space(8.0);
            section(ui, &s.name);
            match &s.kind {
                Kind::Unreadable(why) => callout(ui, &self.t("power_unreadable"), why),
                Kind::NothingPending => quiet(ui, &self.t("power_nothing_pending")),
                Kind::Started { .. } => {}
                Kind::Verdict {
                    rows,
                    forgets,
                    unsaved,
                    worked,
                    hints,
                } => {
                    for r in rows {
                        let who = match r.kept_by {
                            Keeper::Monitor => self.t("power_by_monitor"),
                            Keeper::Computer => self.t("power_by_computer"),
                            Keeper::Unknown => String::new(),
                        };
                        let (ok, key) = match r.verdict {
                            Verdict::Kept => (true, "power_row_kept"),
                            Verdict::Lost => (false, "power_row_lost"),
                            Verdict::Unknown => (false, "power_row_unknown"),
                        };
                        status(
                            ui,
                            ok,
                            &self.tf(
                                key,
                                &[
                                    ("label", r.label.clone()),
                                    ("before", r.before.clone()),
                                    ("now", r.now.clone()),
                                    ("who", who),
                                ],
                            ),
                        );
                    }
                    if *forgets {
                        callout(
                            ui,
                            &self.t("persist_forgets"),
                            &self.t("persist_forgets_why"),
                        );
                    } else if *unsaved {
                        callout(ui, &self.t("power_unsaved"), &self.t("power_unsaved_why"));
                    } else if let Some(w) = worked {
                        status(ui, true, &self.t(&format!("power_worked_{w}")));
                    }
                    if !hints.is_empty() {
                        quiet(ui, &self.tf("stick_hint", &[("codes", hint_codes(hints))]));
                    }
                }
            }
        }
        let any_forgets = done
            .screens
            .iter()
            .any(|s| matches!(&s.kind, Kind::Verdict { forgets: true, .. }));
        if any_forgets {
            self.sign_in_row(ui);
        }
    }

    /// A screenshot run only: the power test and "Check my setup" with lost settings, filled with made-up readings
    /// (a shot run starts no job that reaches a device). Returns the screen to show when the step was one of these.
    pub(super) fn stick_shot_fill(&mut self, step: &str) -> Option<&'static str> {
        use crate::{
            drift::Drift,
            power_test::{Done, Row, ScreenDone},
        };
        self.shot.as_ref()?;
        let row = |label: &str, by: Keeper, before: &str, now: &str, verdict| Row {
            label: label.into(),
            kept_by: by,
            before: before.into(),
            now: now.into(),
            verdict,
        };
        match step {
            "power_test" => {
                self.comfort.tool = Some(Tool::PowerTest);
                self.stick.test = Some(Done {
                    phase: Phase::After {
                        how: "monitor_off".into(),
                    },
                    screens: vec![
                        ScreenDone {
                            key: "example 1".into(),
                            name: "ASUS ROG Swift PG27AQN".into(),
                            kind: Kind::Verdict {
                                rows: vec![
                                    row("Brightness", Keeper::Monitor, "25", "25", Verdict::Kept),
                                    row("Colour mode", Keeper::Monitor, "11", "11", Verdict::Kept),
                                    row("Red gain", Keeper::Monitor, "96", "96", Verdict::Kept),
                                    row(
                                        "Calibration on the screen",
                                        Keeper::Computer,
                                        "on",
                                        "on",
                                        Verdict::Kept,
                                    ),
                                    row(
                                        "Refresh rate",
                                        Keeper::Computer,
                                        "360",
                                        "360",
                                        Verdict::Kept,
                                    ),
                                ],
                                forgets: false,
                                unsaved: false,
                                worked: Some("ddc_save".into()),
                                hints: vec![],
                            },
                        },
                        ScreenDone {
                            key: "example 2".into(),
                            name: "MSI X50".into(),
                            kind: Kind::Verdict {
                                rows: vec![
                                    row("Brightness", Keeper::Monitor, "38", "80", Verdict::Lost),
                                    row("Red gain", Keeper::Monitor, "97", "100", Verdict::Lost),
                                    row(
                                        "Refresh rate",
                                        Keeper::Computer,
                                        "500",
                                        "480",
                                        Verdict::Lost,
                                    ),
                                    row(
                                        "Calibration on the screen",
                                        Keeper::Computer,
                                        "on",
                                        "on",
                                        Verdict::Kept,
                                    ),
                                ],
                                forgets: true,
                                unsaved: false,
                                worked: None,
                                hints: vec![0x2E],
                            },
                        },
                    ],
                });
                Some("extras")
            }
            "fingerprint" | "fingerprint_lost" => {
                use crate::fingerprint::{ColourSpace, Dimming, Fingerprint, LostSetting};
                self.comfort.tool = Some(Tool::PowerTest);
                let fp = |space, on, k: f64| Fingerprint {
                    taken: "2026-12-01 09:00:00".into(),
                    colour_space: space,
                    primaries: None,
                    dimming: Some(Dimming {
                        black_dark: if on { 0.021 } else { 0.139 },
                        black_bright: if on { 0.166 } else { 0.139 },
                        on,
                    }),
                    gamma: 2.18,
                    white_k: k,
                    white_nits: 104.0,
                    window_ratio: 0.97,
                };
                let lost = (step == "fingerprint_lost").then(|| {
                    vec![
                        LostSetting {
                            key: "colour_space",
                            label: self.t("fp_label_colour_space"),
                            sentence: self.tf(
                                "fp_lost_colour_space",
                                &[
                                    ("now", self.t("fp_colour_native")),
                                    (
                                        "how",
                                        self.tf(
                                            "fp_how_path",
                                            &[(
                                                "path",
                                                "Color menu, Display Color Space, sRGB".into(),
                                            )],
                                        ),
                                    ),
                                ],
                            ),
                        },
                        LostSetting {
                            key: "dimming",
                            label: self.t("fp_label_dimming"),
                            sentence: self
                                .tf("fp_lost_dimming_on", &[("how", self.t("fp_how_menu"))]),
                        },
                    ]
                });
                self.stick.fp = vec![fingerprint::Done {
                    key: "example 1".into(),
                    name: "ASUS ROG Swift PG27AQN".into(),
                    fingerprint: if lost.is_some() {
                        fp(ColourSpace::Native, true, 6480.0)
                    } else {
                        fp(ColourSpace::Srgb, false, 6510.0)
                    },
                    lost,
                }];
                Some("extras")
            }
            "power_test_wait" => {
                self.comfort.tool = Some(Tool::PowerTest);
                self.stick.store.screens.insert(
                    "example 1".into(),
                    persist::Learned {
                        pending: Some(persist::Pending {
                            started: "2026-12-01 09:00:00".into(),
                            saved_before: true,
                            readings: vec![],
                            sweep: Default::default(),
                        }),
                        ..persist::Learned::default()
                    },
                );
                Some("extras")
            }
            "setup_lost" | "since" => {
                self.comfort.tool = (step == "setup_lost").then_some(Tool::Setup);
                let resolved = |forgets| Resolved {
                    strategies: vec!["vendor_app".into(), "ddc_save".into(), "os_side".into()],
                    ddc_save: true,
                    vendor_app: Some("MSI Gaming Intelligence".into()),
                    forgets,
                    ..Resolved::default()
                };
                self.stick.store.sign_in_restore = false;
                self.comfort.report = Some(setup_check::Report {
                    screens: vec![setup_check::ScreenRow {
                        name: "MSI X50".into(),
                        key: "example 2".into(),
                        present: true,
                        monitor: MonitorState::Different(vec![
                            Drift {
                                code: 0x10,
                                label: "Brightness".into(),
                                saved: 38,
                                now: 80,
                                went_back: true,
                            },
                            Drift {
                                code: 0x16,
                                label: "Red gain".into(),
                                saved: 97,
                                now: 100,
                                went_back: true,
                            },
                        ]),
                        persist: resolved(true),
                        hint_codes: vec![0x2E],
                        curves: setup_check::Curves::NotLoaded,
                        profile: Some("MSI X50 \u{b7} Dark room \u{b7} 2026-12-01.icm".into()),
                        refresh_hz: 480.0,
                        best_hz: 500.0,
                        refresh_low: true,
                        no_op_chip: false,
                    }],
                    loader: Some(true),
                    mac: vec![],
                    mac_reminders: vec![],
                });
                Some(if step == "since" { "welcome" } else { "extras" })
            }
            _ => None,
        }
    }
}
