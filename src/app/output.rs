//! The HDR and 3D LUT extras' screens and session state. Each is one optional step reached from the "This screen is done"
//! screen. Every number is in `data/hdr.toml` and `data/lut.toml`, every word in `data/ui/en.toml`.

use super::{
    App,
    theme::{self, body, callout, choice_row, disclosure, meta, quiet, section, status, value_row},
};
use crate::{
    hdr,
    jobs::{Fix, Job, Request},
    lut, mhc2,
    naming::Naming,
    sys,
};
use eframe::egui::Ui;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

/// A finished 3D LUT of one screen.
pub struct LutDone {
    pub file: String,
    pub folder: PathBuf,
    pub check: lut::Check,
}

/// The HDR run of one screen.
pub struct HdrRun {
    pub analysis: hdr::Analysis,
    pub console: Vec<hdr::ConsoleHelp>,
    /// The profile file made from it (not yet used by Windows).
    pub profile: Option<PathBuf>,
}

pub struct Output {
    pub lut_cfg: Option<lut::Config>,
    pub hdr_cfg: Option<hdr::Config>,
    pub spec: lut::Spec,
    pub more: bool,
    pub lut_done: BTreeMap<usize, LutDone>,
    pub hdr: BTreeMap<usize, HdrRun>,
    pub wants_lut: BTreeSet<usize>,
    pub wants_hdr: BTreeSet<usize>,
    pub error: Option<String>,
    pub console_open: bool,
}

impl Output {
    pub fn load(warn: &mut Vec<String>) -> Output {
        let mut keep = |e: anyhow::Error| warn.push(format!("{e:#}"));
        let lut_cfg = lut::config().map_err(&mut keep).ok();
        let hdr_cfg = hdr::config().map_err(&mut keep).ok();
        let spec = lut_cfg
            .as_ref()
            .and_then(|c| {
                c.preset
                    .first()
                    .and_then(|p| c.preset_spec(&p.id, None).ok())
            })
            .unwrap_or(lut::Spec {
                input: "rec709".into(),
                curve: "bt1886".into(),
                range: "full".into(),
                format: "cube".into(),
                size: 33,
                calibration: "loaded".into(),
            });
        Output {
            lut_cfg,
            hdr_cfg,
            spec,
            more: false,
            lut_done: BTreeMap::new(),
            hdr: BTreeMap::new(),
            wants_lut: BTreeSet::new(),
            wants_hdr: BTreeSet::new(),
            error: None,
            console_open: false,
        }
    }

    /// Forget what a screen's last run left, when it is measured again.
    pub fn reset(&mut self, idx: usize) {
        self.wants_lut.remove(&idx);
        self.wants_hdr.remove(&idx);
        self.lut_done.remove(&idx);
        self.hdr.remove(&idx);
    }
}

impl App {
    // ---- 3D LUT --------------------------------------------------------------------------------------------------------

    fn start_lut(&mut self, i: usize, spec: lut::Spec) {
        self.output.error = None;
        let d = &self.displays[i];
        let (Some(profile), Some(dirs), Some(cfg)) = (
            d.profile.clone(),
            d.dirs.clone(),
            self.output.lut_cfg.clone(),
        ) else {
            self.output.error = Some(self.t("lut_no_profile"));
            return;
        };
        let word = match cfg.target_word(&spec) {
            Ok(w) => w,
            Err(e) => {
                self.output.error = Some(format!("{e:#}"));
                return;
            }
        };
        let naming = Naming::load();
        let stem =
            naming.profile_stem(&d.friendly, &word, chrono::Local::now().date_naive(), false);
        let cal = d.cal.clone();
        self.output.spec = spec.clone();
        self.spawn(Request::Lut {
            idx: i,
            spec,
            profile,
            cal,
            work: dirs.work(),
            out: dirs.profiles(),
            stem,
        });
    }

    pub(super) fn on_lut(&mut self, idx: usize, done: crate::lut::Exported) {
        let file = done
            .table
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = done.table.parent().map(PathBuf::from).unwrap_or_default();
        self.output.lut_done.insert(
            idx,
            LutDone {
                file,
                folder,
                check: done.check,
            },
        );
    }

    fn lut_choices(&mut self, ui: &mut Ui, cfg: &lut::Config, has_cal: bool) {
        let s = &mut self.output.spec;
        let texts = &self.texts;
        section(ui, &texts.get("lut_h_input"));
        for x in &cfg.input {
            if choice_row(ui, s.input == x.id, &texts.get(&x.label_key), "").clicked() {
                s.input = x.id.clone();
                if s.curve == "srgb" && x.id != "srgb" {
                    s.curve = "bt1886".into();
                }
            }
        }
        section(ui, &texts.get("lut_h_curve"));
        for x in cfg
            .curve
            .iter()
            .filter(|c| c.only_input.as_ref().is_none_or(|i| *i == s.input))
        {
            if choice_row(ui, s.curve == x.id, &texts.get(&x.label_key), "").clicked() {
                s.curve = x.id.clone();
            }
        }
        meta(ui, &texts.get("lut_curve_note"));
        section(ui, &texts.get("lut_h_range"));
        for x in &cfg.range {
            if choice_row(ui, s.range == x.id, &texts.get(&x.label_key), "").clicked() {
                s.range = x.id.clone();
            }
        }
        section(ui, &texts.get("lut_h_format"));
        for x in &cfg.format {
            if choice_row(ui, s.format == x.id, &texts.get(&x.label_key), "").clicked() {
                s.format = x.id.clone();
            }
        }
        meta(ui, &texts.get("lut_fmt_note"));
        if cfg.format.iter().any(|f| f.id == s.format && f.uses_size) {
            section(ui, &texts.get("lut_h_size"));
            ui.horizontal_wrapped(|ui| {
                for n in &cfg.sizes {
                    if theme::secondary_button(ui, &n.to_string(), s.size != *n).clicked() {
                        s.size = *n;
                    }
                }
            });
        } else {
            meta(ui, &texts.get("lut_madvr_size"));
        }
        section(ui, &texts.get("lut_h_cal"));
        for x in &cfg.calibration {
            let usable = x.id != "baked" || has_cal;
            if choice_row(
                ui,
                s.calibration == x.id && usable,
                &texts.get(&x.label_key),
                "",
            )
            .clicked()
                && usable
            {
                s.calibration = x.id.clone();
            }
        }
        meta(ui, &texts.get("lut_cal_note"));
        if !has_cal {
            meta(ui, &texts.get("lut_cal_missing"));
        }
    }

    /// A screenshot run only: `MC_SHOT_LUT_PROFILE` (a profile file) and `MC_SHOT_HDR_READINGS` (a readings file) fill the
    /// two screens with a real table made from that profile and a real analysis of those readings, so the pictures show
    /// the finished state. Nothing is measured and no screen is changed.
    pub(super) fn shot_demo(&mut self, i: usize) {
        if self.shot.is_none() {
            return;
        }
        if let (Ok(p), Some(cfg)) = (
            std::env::var("MC_SHOT_LUT_PROFILE"),
            self.output.lut_cfg.clone(),
        ) && self.displays[i].profile.is_none()
        {
            self.displays[i].profile = Some(PathBuf::from(&p));
            self.output.more = std::env::var("MC_SHOT_LUT_MORE").is_ok();
            let dir = crate::paths::stick_root().join("target").join("shots-d");
            let spec = self.output.spec.clone();
            if let Ok(word) = cfg.target_word(&spec)
                && let Ok(done) = lut::export(
                    &cfg,
                    &spec,
                    std::path::Path::new(&p),
                    None,
                    &dir.join("work"),
                    &dir.join("luts"),
                    &format!("Demo · {word}"),
                    |_| {},
                )
            {
                self.on_lut(i, done);
            }
        }
        if let Ok(f) = std::env::var("MC_SHOT_HDR_READINGS")
            && !self.output.hdr.contains_key(&i)
            && let Some(cfg) = self.output.hdr_cfg.clone()
            && let Ok(m) = crate::hdr_cli::read_measured(std::path::Path::new(&f), &cfg)
        {
            self.on_hdr(i, m);
            self.output.console_open = true;
        }
    }

    pub(super) fn s_lut(&mut self, ui: &mut Ui) {
        if let Some(i) = self.pos.display {
            self.shot_demo(i);
        }
        self.head_named(ui, "lut");
        let Some(i) = self.pos.display else { return };
        let Some(cfg) = self.output.lut_cfg.clone() else {
            return;
        };
        if self.displays[i].profile.is_none() {
            callout(ui, &self.t("lut_no_profile"), "");
            return;
        }
        let busy = self.busy == Some(Job::Lut);
        for p in &cfg.preset {
            ui.add_space(4.0);
            body(ui, &self.t(&p.note_key));
            ui.horizontal_wrapped(|ui| {
                for &n in &p.sizes {
                    let label = self.tf(
                        "lut_preset_button",
                        &[("name", self.t(&p.label_key)), ("size", n.to_string())],
                    );
                    if theme::primary_button(ui, &label, !self.is_busy()).clicked()
                        && let Ok(spec) = cfg.preset_spec(&p.id, Some(n))
                    {
                        self.start_lut(i, spec);
                    }
                }
            });
        }
        ui.add_space(8.0);
        if disclosure(ui, self.output.more, &self.t("lut_more")).clicked() {
            self.output.more = !self.output.more;
        }
        if self.output.more {
            let has_cal = self.displays[i].cal.is_some();
            self.lut_choices(ui, &cfg, has_cal);
            ui.add_space(8.0);
            if theme::secondary_button(ui, &self.t("btn_lut_make"), !self.is_busy()).clicked() {
                let spec = self.output.spec.clone();
                self.start_lut(i, spec);
            }
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("lut_working"));
            });
        }
        if let Some(e) = self.output.error.clone() {
            callout(ui, &self.t("lut_failed"), &e);
        }
        if let Some(done) = self.output.lut_done.get(&i) {
            ui.add_space(12.0);
            let c = &done.check;
            status(
                ui,
                c.pass,
                &self.t(if c.pass {
                    "lut_check_pass"
                } else {
                    "lut_check_fail"
                }),
            );
            ui.add_space(4.0);
            meta(ui, &self.t("lut_row_file"));
            body(ui, &done.file);
            ui.add_space(4.0);
            value_row(
                ui,
                &self.t("lut_row_greys"),
                &format!("{:.2} L*", c.grey_l_worst),
                &self.t("lut_row_greys_desc"),
            );
            if let Some(w) = c.colour_uv_worst {
                value_row(
                    ui,
                    &self.t("lut_row_colours"),
                    &format!("{w:.4}"),
                    &self.tf(
                        "lut_row_colours_desc",
                        &[
                            ("judged", c.colours_judged.to_string()),
                            ("total", c.colours_total.to_string()),
                        ],
                    ),
                );
            }
            for l in &c.file {
                meta(ui, l);
            }
            meta(ui, &self.t("lut_check_note"));
            let folder = done.folder.clone();
            if theme::secondary_button(ui, &self.t("btn_show_folder"), true).clicked() {
                let _ = sys::open_path(&folder);
            }
        }
    }

    // ---- HDR -----------------------------------------------------------------------------------------------------------

    fn hdr_notes(&self, a: &hdr::Analysis) -> Vec<String> {
        a.notes
            .iter()
            .map(|n| {
                let vars: Vec<(&str, String)> = n
                    .args
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.clone()))
                    .collect();
                self.tf(&n.key, &vars)
            })
            .collect()
    }

    pub(super) fn on_hdr(&mut self, idx: usize, m: hdr::Measured) {
        let Some(cfg) = self.output.hdr_cfg.clone() else {
            return;
        };
        let edid = self.displays[idx].d.edid.clone();
        match hdr::analyse(&cfg, &m, edid.as_ref(), None) {
            Ok(a) => {
                let console = hdr::console_help(&cfg, &a, cfg.profile.min_nits_when_unreadable);
                self.output.hdr.insert(
                    idx,
                    HdrRun {
                        analysis: a,
                        console,
                        profile: None,
                    },
                );
            }
            Err(e) => self.output.error = Some(format!("{e:#}")),
        }
    }

    /// Read each screen's HDR state again (a person may have switched it in Settings) and copy only that onto the screens
    /// already listed, matched by their system name.
    pub(super) fn refresh_hdr_state(&mut self) {
        if self.shot.is_some() {
            return;
        }
        if let Ok(list) = crate::display::list() {
            for d in &mut self.displays {
                if let Some(fresh) = list.iter().find(|x| x.gdi_name == d.d.gdi_name) {
                    d.d.hdr.clone_from(&fresh.hdr);
                }
            }
        }
    }

    /// Switch HDR on or off for a screen, as the switch in the system's display settings does, then read the state
    /// again. A screenshot run switches nothing. This is the system's own setting, not a monitor change: it does not
    /// go through the change log, and the same button puts it back.
    pub(super) fn switch_hdr(&mut self, i: usize, on: bool) {
        if self.shot.is_some() || self.is_busy() {
            return;
        }
        let Some(name) = self.displays.get(i).map(|d| d.d.gdi_name.clone()) else {
            return;
        };
        match crate::display::set_hdr(&name, on) {
            Ok(()) => {
                // Windows takes a moment to re-light the screen in the new mode.
                std::thread::sleep(std::time::Duration::from_millis(1500));
                self.refresh_hdr_state();
                self.note = None;
            }
            Err(e) => self.note = Some(format!("{}: {e:#}", self.t("hdr_switch_failed"))),
        }
    }

    fn start_hdr(&mut self, i: usize) {
        self.output.error = None;
        self.comfort.lines.clear();
        let Some(cfg) = self.output.hdr_cfg.clone() else {
            return;
        };
        let unit = self.unit(i);
        let plan = hdr::build_plan(&cfg, &unit.display);
        self.spawn(Request::Hdr { unit, plan });
    }

    /// Write the Windows HDR profile for the readings as a new file in the screen's Profiles folder.
    fn make_hdr_profile(&mut self, i: usize) {
        self.output.error = None;
        let (Some(cfg), Some(dirs)) = (self.output.hdr_cfg.clone(), self.displays[i].dirs.clone())
        else {
            return;
        };
        let Some(run) = self.output.hdr.get(&i) else {
            return;
        };
        let result = (|| -> anyhow::Result<PathBuf> {
            let n = mhc2::Numbers::from_analysis(&run.analysis, &cfg.profile)
                .ok_or_else(|| anyhow::anyhow!("the readings lack the white or the primaries"))?;
            let naming = Naming::load();
            let today = chrono::Local::now().date_naive();
            let name = &self.displays[i].friendly;
            let title = naming.profile_title(name, &cfg.profile.target_word, today, false);
            let bytes = mhc2::build(&n, &title, &cfg.profile.copyright, chrono::Utc::now())?;
            let out = dirs.profiles();
            std::fs::create_dir_all(&out)?;
            let stem = naming.profile_stem(name, &cfg.profile.target_word, today, false);
            let path = out.join(naming.unique_file(&[out.as_path()], &stem, "icm"));
            std::fs::write(&path, bytes)?;
            Ok(path)
        })();
        match result {
            Ok(p) => {
                if let Some(r) = self.output.hdr.get_mut(&i) {
                    r.profile = Some(p);
                }
            }
            Err(e) => self.output.error = Some(format!("{e:#}")),
        }
    }

    pub(super) fn s_hdr(&mut self, ui: &mut Ui) {
        if let Some(i) = self.pos.display {
            self.shot_demo(i);
        }
        self.head_named(ui, "hdr");
        let Some(i) = self.pos.display else { return };
        let Some(cfg) = self.output.hdr_cfg.clone() else {
            return;
        };
        let on = hdr::hdr_on(&self.displays[i].d);
        if !on && !self.output.hdr.contains_key(&i) {
            callout(ui, &self.t("hdr_off_title"), &self.t("hdr_off_body"));
            ui.horizontal_wrapped(|ui| {
                // Windows: the program switches HDR on itself; elsewhere the system's own settings open.
                if cfg!(windows) {
                    if theme::primary_button(ui, &self.t("btn_hdr_on"), !self.is_busy()).clicked() {
                        self.switch_hdr(i, true);
                    }
                } else if theme::secondary_button(ui, &self.t("btn_open_displays_settings"), true)
                    .clicked()
                {
                    let _ = sys::open_settings(sys::Settings::Displays);
                }
                if theme::secondary_button(ui, &self.t("btn_check_again"), true).clicked() {
                    self.refresh_hdr_state();
                }
            });
            return;
        }
        let busy = self.busy == Some(Job::Hdr);
        if !self.output.hdr.contains_key(&i) {
            callout(
                ui,
                &self.t("hdr_before_title"),
                &self.tf(
                    "hdr_before_body",
                    &[("max", format!("{:.0}", cfg.meter.default_max_nits))],
                ),
            );
            ui.add_space(8.0);
            meta(ui, &self.t("hdr_osd_note"));
            if cfg!(target_os = "macos") {
                meta(ui, &self.t("hdr_mac_note"));
            }
            ui.add_space(8.0);
            if busy {
                self.progress_inline(ui, "hdr_progress");
            } else if theme::primary_button(ui, &self.t("btn_hdr_start"), !self.is_busy()).clicked()
            {
                self.start_hdr(i);
            }
        }
        if let Some(e) = self.output.error.clone().or_else(|| self.error_text()) {
            callout(ui, &self.t("hdr_failed"), &e);
        }
        let Some(run) = self.output.hdr.get(&i) else {
            return;
        };
        let a = run.analysis.clone();
        let console = run.console.clone();
        let profile = run.profile.clone();
        section(ui, &self.t("hdr_h_peak"));
        for (pct, nits) in &a.peaks {
            let counted = *pct == cfg.measure.peak_window_pct;
            value_row(
                ui,
                &self.tf("hdr_row_window", &[("pct", format!("{pct}"))]),
                &format!("{nits:.0} cd/m2"),
                &if counted {
                    self.t("hdr_row_counted")
                } else {
                    String::new()
                },
            );
        }
        value_row(
            ui,
            &self.t("hdr_row_black"),
            &a.black_nits
                .map_or_else(|| self.t("hdr_black_low"), |b| format!("{b:.3} cd/m2")),
            "",
        );
        if let Some(w) = a.white_xy {
            value_row(
                ui,
                &self.t("hdr_row_white"),
                &format!("{:.4}, {:.4}", w[0], w[1]),
                "",
            );
        }
        section(ui, &self.t("hdr_h_curve"));
        let worst = a
            .tracking
            .iter()
            .filter(|t| t.target_nits >= cfg.judge.track_from_nits)
            .map(|t| t.error_pct.abs())
            .fold(0.0, f64::max);
        value_row(
            ui,
            &self.t("hdr_row_tracking"),
            &format!("{worst:.0}%"),
            &self.t("hdr_row_tracking_desc"),
        );
        value_row(
            ui,
            &self.t("hdr_row_rolloff"),
            &a.rolloff_code.map_or_else(
                || self.t("hdr_none"),
                |c| format!("{:.0} cd/m2", hdr::pq_to_nits(c)),
            ),
            &self.t("hdr_row_rolloff_desc"),
        );
        value_row(
            ui,
            &self.t("hdr_row_clip"),
            &a.clip
                .map_or_else(|| self.t("hdr_none"), |(_, n)| format!("{n:.0} cd/m2")),
            &self.t("hdr_row_clip_desc"),
        );
        for n in self.hdr_notes(&a) {
            ui.add_space(4.0);
            callout(ui, &n, "");
        }
        // The Windows HDR profile.
        if cfg!(windows) && a.through.is_some() {
            // The readings include another HDR profile's correction, so no profile is made from them.
            section(ui, &self.t("hdr_h_profile"));
            body(
                ui,
                &self.tf(
                    "hdr_profile_blocked",
                    &[("name", a.through.clone().unwrap_or_default())],
                ),
            );
        } else if cfg!(windows) {
            section(ui, &self.t("hdr_h_profile"));
            body(ui, &self.t("hdr_profile_body"));
            match profile {
                None => {
                    if theme::secondary_button(ui, &self.t("btn_hdr_make_profile"), !self.is_busy())
                        .clicked()
                    {
                        self.make_hdr_profile(i);
                    }
                }
                Some(p) => {
                    meta(ui, &self.t("hdr_row_profile"));
                    body(
                        ui,
                        &p.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    );
                    meta(ui, &self.t("hdr_profile_effect"));
                    if theme::primary_button(ui, &self.t("btn_hdr_use_profile"), !self.is_busy())
                        .clicked()
                    {
                        self.comfort.error = None;
                        self.comfort.lines.clear();
                        let unit = self.unit(i);
                        self.spawn(Request::Fix {
                            unit,
                            fix: Fix::HdrProfile(p),
                        });
                    }
                }
            }
            for l in self.comfort.lines.clone() {
                status(ui, true, &l);
            }
            if let Some(e) = self.comfort.error.clone() {
                callout(ui, &self.t("hdr_profile_failed"), &e);
            }
        }
        // Game consoles.
        ui.add_space(8.0);
        if disclosure(ui, self.output.console_open, &self.t("hdr_console_title")).clicked() {
            self.output.console_open = !self.output.console_open;
        }
        if self.output.console_open {
            for c in &console {
                section(ui, &self.t(&c.label_key));
                body(ui, &self.t(&c.steps_key));
                for (label, v) in &c.rows {
                    ui.horizontal(|ui| {
                        value_row(ui, &self.t(label), &v.clone(), "");
                        if theme::text_button(ui, &self.t("btn_copy")).clicked() {
                            ui.ctx().copy_text(v.clone());
                        }
                    });
                }
            }
        }
    }
}
