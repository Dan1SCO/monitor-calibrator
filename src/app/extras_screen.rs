//! The Extras screen and the card of extras on a finished screen, both drawn from `data/extras.toml`, and the signal
//! check (a USB capture device reads a grey wedge). The main path never needs any of them.

use super::{
    Act, App, Overlay, OverlayKind,
    comfort::Tool,
    theme::{
        self, action_row, body, callout, choice_row, disclosure, meta, quiet, section, status,
    },
};
use crate::{
    data::read_toml,
    flow::Pos,
    paths,
    signal::{self, Findings, Range},
};
use eframe::egui::{self, Color32, Rect, Ui, pos2, vec2};
use serde::Deserialize;
use std::sync::mpsc::{Receiver, channel};

#[derive(Debug, Clone, Deserialize)]
pub struct ExtraDef {
    pub id: String,
    /// "start" (the Extras screen) or "screen" (the card on a finished screen).
    pub scope: String,
    pub label: String,
    pub desc: String,
    #[serde(default)]
    pub when: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ExtrasFile {
    extra: Vec<ExtraDef>,
}

pub fn load() -> Result<Vec<ExtraDef>, anyhow::Error> {
    Ok(read_toml::<ExtrasFile>(&paths::data_dir().join("extras.toml"))?.extra)
}

/// What the signal check's worker thread sends back.
enum Msg {
    Devices(Result<Vec<String>, String>),
    Frame(Result<Findings, String>),
}

/// The signal check's session state.
#[derive(Default)]
pub struct SignalState {
    pub cfg: Option<signal::Config>,
    pub devices: Option<Vec<String>>,
    pub chosen: Option<usize>,
    pub result: Option<Findings>,
    pub error: Option<String>,
    /// Where the grey steps were last written for a stick, and a note about the video.
    pub saved: Option<String>,
    pub numbers_open: bool,
    rx: Option<Receiver<Msg>>,
    /// What the worker is doing: "list" or "read".
    working: Option<&'static str>,
}

impl SignalState {
    pub fn busy(&self) -> bool {
        self.working.is_some()
    }
}

impl App {
    fn extra_visible(&self, e: &ExtraDef, idx: Option<usize>) -> bool {
        let d = idx.and_then(|i| self.displays.get(i));
        match e.when.as_deref() {
            None => true,
            Some("has_screens") => self.detected && !self.displays.is_empty(),
            Some("has_report") => self.latest_report().is_some(),
            Some("can_compare") => {
                d.is_some_and(|d| (d.installed || d.profile.is_some()) && d.argyll_no.is_some())
            }
            Some("apple") => idx.is_some_and(|i| self.apple_fine_tune_capable(i)),
            Some("hdr_possible") => {
                d.is_some_and(|d| d.d.hdr.as_ref().is_some_and(|h| h.supported))
            }
            Some("has_profile") => d.is_some_and(|d| d.profile.is_some()),
            Some(_) => true,
        }
    }

    // The Extras screen.

    pub(super) fn s_extras(&mut self, ui: &mut Ui) {
        theme::title(ui, &self.t("extras_title"));
        body(ui, &self.t("extras_body"));
        ui.add_space(8.0);
        let list: Vec<ExtraDef> = self
            .extras
            .iter()
            .filter(|e| e.scope == "start" && self.extra_visible(e, None))
            .cloned()
            .collect();
        for e in &list {
            if action_row(ui, &self.t(&e.label), &self.t(&e.desc), !self.is_busy()).clicked() {
                self.run_start_extra(&e.id);
            }
        }
        match self.comfort.tool {
            Some(Tool::Setup) => self.setup_panel(ui),
            Some(Tool::DayNight) => self.daynight_panel(ui),
            Some(Tool::PowerTest) => self.power_panel(ui),
            None => {}
        }
        if self.comfort.tool.is_some() && self.comfort.tool != Some(Tool::PowerTest) {
            for l in self.comfort.lines.clone() {
                status(ui, true, &l);
            }
            if let Some(e) = self.comfort.error.clone() {
                callout(ui, &self.t("tool_failed"), &e);
            }
        }
        if self.signal_open {
            self.signal_panel(ui);
        }
        if self.check.open {
            self.check_panel(ui);
        }
        ui.add_space(8.0);
        if disclosure(ui, self.observer_open, &self.t("extras_measuring")).clicked() {
            self.observer_open = !self.observer_open;
        }
        if self.observer_open {
            self.observer_choices(ui);
        }
    }

    fn run_start_extra(&mut self, id: &str) {
        match id {
            "check_screen" => {
                self.signal_open = false;
                self.comfort.tool = None;
                self.open_check();
            }
            "install_manage" => {
                self.install.refresh();
                self.go(Pos::new("install", None));
            }
            "physical_palette" => {
                self.palette_ensure_cfg();
                self.go(Pos::new("palette", None));
            }
            "check_setup" => {
                self.signal_open = false;
                self.comfort.tool = Some(Tool::Setup);
                self.comfort.lines.clear();
                self.start_setup_check();
            }
            "day_night" => {
                self.signal_open = false;
                self.comfort.tool = Some(if self.comfort.tool == Some(Tool::DayNight) {
                    Tool::Setup
                } else {
                    Tool::DayNight
                });
                self.comfort.lines.clear();
                self.comfort.error = None;
            }
            "power_test" => {
                self.signal_open = false;
                self.stick.error = None;
                self.comfort.tool = if self.comfort.tool == Some(Tool::PowerTest) {
                    None
                } else {
                    Some(Tool::PowerTest)
                };
            }
            "signal_check" => {
                self.comfort.tool = None;
                self.signal_open = !self.signal_open;
                if self.signal_open && self.signal.cfg.is_none() {
                    match signal::config() {
                        Ok(c) => self.signal.cfg = Some(c),
                        Err(e) => self.signal.error = Some(format!("{e:#}")),
                    }
                }
            }
            "television" => {
                // The television goal is chosen here, so the goal screen is skipped.
                self.goal = Some("tv".into());
                self.go(Pos::new("plug_in", None));
            }
            "past_report" => self.act(Act::OpenReport),
            _ => {}
        }
    }

    // The card on a finished screen.

    pub(super) fn extras_card(&mut self, ui: &mut Ui, i: usize) {
        let list: Vec<ExtraDef> = self
            .extras
            .iter()
            .filter(|e| e.scope == "screen" && self.extra_visible(e, Some(i)))
            .cloned()
            .collect();
        if list.is_empty() {
            return;
        }
        ui.add_space(12.0);
        section(ui, &self.t("done_more"));
        for e in &list {
            if action_row(ui, &self.t(&e.label), &self.t(&e.desc), !self.is_busy()).clicked() {
                self.run_screen_extra(&e.id, i);
            }
        }
        if self.displays[i].even.summary.is_some() {
            meta(ui, &self.t("done_even_have"));
        }
    }

    fn run_screen_extra(&mut self, id: &str, i: usize) {
        match id {
            "fine_tune" => self.act(Act::WantFineTune),
            "physical_palette" => {
                self.palette_ensure_cfg();
                self.go(Pos::new("palette", Some(i)));
            }
            "evenness" => self.act(Act::WantEvenness),
            "save_reference" => {
                self.note = Some(match self.save_as_reference(i) {
                    None => self.tf("done_reference_saved", &[("name", self.name_of(i))]),
                    Some(e) => e,
                });
            }
            "compare" => {
                self.comfort.wants_compare.insert(i);
                self.go(Pos::new("compare", Some(i)));
            }
            "apple_fine_tune" => {
                self.comfort.wants_apple.insert(i);
                self.go(Pos::new("apple_fine_tune", Some(i)));
            }
            "hdr" => {
                self.output.wants_hdr.insert(i);
                self.go(Pos::new("hdr", Some(i)));
            }
            "lut" => {
                self.output.wants_lut.insert(i);
                self.go(Pos::new("lut", Some(i)));
            }
            _ => {}
        }
    }

    // The signal check.

    /// A screenshot run only: `MC_SHOT_SIGNAL` is "raw file,WxH,format" and fills the result; the device list is a
    /// made-up one. Nothing is opened.
    pub(super) fn signal_shot_fill(&mut self) {
        if self.shot.is_none() || std::env::var("MC_SHOT_SIGNAL").is_err() {
            return;
        }
        self.signal_open = true;
        let cfg = match signal::config() {
            Ok(c) => c,
            Err(e) => {
                self.signal.error = Some(format!("{e:#}"));
                return;
            }
        };
        self.signal.devices = Some(vec!["USB capture device (example)".into()]);
        self.signal.chosen = Some(0);
        if let Ok(spec) = std::env::var("MC_SHOT_SIGNAL") {
            let parts: Vec<&str> = spec.split(',').collect();
            if let [file, size, fmt] = parts[..]
                && let Some((w, h)) = size
                    .split_once('x')
                    .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
                && let Ok(bytes) = std::fs::read(file)
                && let Ok(y) = signal::luma(&bytes, fmt, w, h)
            {
                self.signal.result = Some(signal::analyse(
                    &cfg,
                    &signal::Frame {
                        y,
                        width: w,
                        height: h,
                        format: fmt.to_string(),
                        fps: Some(60.0),
                    },
                ));
            }
        }
        self.signal.numbers_open = std::env::var("MC_SHOT_SIGNAL_NUMBERS").is_ok();
        self.signal.cfg = Some(cfg);
    }

    /// A screenshot run only: `MC_SHOT_DONE` is a saved measurement (.ti3); the first screen then shows it as the finished
    /// result, with its profile and installed marks, so the "done" screen and its card of extras can be looked at.
    pub(super) fn done_shot_fill(&mut self) {
        if self.shot.is_none() {
            return;
        }
        let Ok(path) = std::env::var("MC_SHOT_DONE") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        if let Ok(t) = crate::ti3::Ti3::read(&path)
            && let Ok(a) = crate::analyse::analyse(&t)
            && let Some(d) = self.displays.first_mut()
        {
            d.after = Some(a);
            d.profile = Some(path);
            d.installed = true;
        }
        if let Ok(p) = std::env::var("MC_SHOT_BEFORE")
            && let Ok(t) = crate::ti3::Ti3::read(std::path::Path::new(&p))
            && let Ok(a) = crate::analyse::analyse(&t)
            && let Some(d) = self.displays.first_mut()
        {
            d.before = Some(a);
        }
        if let Ok(k) = std::env::var("MC_SHOT_TARGET") {
            self.target_key = k;
        }
    }

    fn signal_poll(&mut self) {
        let Some(rx) = &self.signal.rx else { return };
        let Ok(msg) = rx.try_recv() else { return };
        self.signal.rx = None;
        self.signal.working = None;
        match msg {
            Msg::Devices(Ok(list)) => {
                self.signal.chosen = (list.len() == 1).then_some(0);
                self.signal.devices = Some(list);
            }
            Msg::Frame(Ok(f)) => {
                self.signal.result = Some(f);
                self.signal.error = None;
            }
            Msg::Devices(Err(e)) | Msg::Frame(Err(e)) => self.signal.error = Some(e),
        }
    }

    fn signal_start(&mut self, what: &'static str) {
        if self.shot.is_some() {
            return;
        }
        let Some(cfg) = self.signal.cfg.clone() else {
            return;
        };
        let (tx, rx) = channel();
        self.signal.rx = Some(rx);
        self.signal.working = Some(what);
        self.signal.error = None;
        let ctx = self.ctx.clone();
        if what == "list" {
            std::thread::spawn(move || {
                let r = signal::devices(&cfg).map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::Devices(r));
                ctx.request_repaint();
            });
        } else if let Some(name) = self
            .signal
            .chosen
            .and_then(|i| self.signal.devices.as_ref()?.get(i).cloned())
        {
            self.signal.result = None;
            std::thread::spawn(move || {
                let r = signal::capture(&cfg, &name)
                    .map(|f| signal::analyse(&cfg, &f))
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::Frame(r));
                ctx.request_repaint();
            });
        }
    }

    fn signal_panel(&mut self, ui: &mut Ui) {
        self.signal_poll();
        if self.signal.working.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
        }
        section(ui, &self.t("signal_title"));
        body(ui, &self.t("signal_body"));
        ui.add_space(8.0);
        let Some(cfg) = self.signal.cfg.clone() else {
            if let Some(e) = self.signal.error.clone() {
                callout(ui, &self.t("tool_failed"), &e);
            }
            return;
        };
        // 1. The picture to show.
        quiet(ui, &self.t("signal_step_show"));
        ui.horizontal_wrapped(|ui| {
            if theme::secondary_button(ui, &self.t("btn_signal_save"), !self.is_busy()).clicked()
                && self.shot.is_none()
            {
                let out = paths::stick_root().join(&cfg.wedge.folder);
                self.signal.saved = Some(match signal::write_wedge(&cfg, &out) {
                    Ok(f) => match (f.video, f.video_note) {
                        (Some(_), _) => self.tf(
                            "signal_saved_video",
                            &[("folder", out.display().to_string())],
                        ),
                        (None, note) => format!(
                            "{} {}",
                            self.tf("signal_saved", &[("folder", out.display().to_string())]),
                            note.unwrap_or_default()
                        ),
                    },
                    Err(e) => format!("{e:#}"),
                });
            }
            if self.displays.len() > 1 {
                for i in 0..self.displays.len() {
                    let label = self.tf("btn_signal_show", &[("name", self.name_of(i))]);
                    if theme::secondary_button(ui, &label, self.shot.is_none()).clicked() {
                        self.overlays.retain(|o| o.kind != OverlayKind::Wedge);
                        self.overlays.push(Overlay {
                            idx: i,
                            kind: OverlayKind::Wedge,
                            until: None,
                        });
                    }
                }
                if self.overlays.iter().any(|o| o.kind == OverlayKind::Wedge)
                    && theme::secondary_button(ui, &self.t("btn_signal_hide"), true).clicked()
                {
                    self.overlays.retain(|o| o.kind != OverlayKind::Wedge);
                }
            }
        });
        if let Some(s) = self.signal.saved.clone() {
            meta(ui, &s);
        }
        // 2. The capture device.
        ui.add_space(8.0);
        quiet(ui, &self.t("signal_step_device"));
        if theme::secondary_button(
            ui,
            &self.t("btn_signal_look"),
            !self.is_busy() && !self.signal.busy(),
        )
        .clicked()
        {
            self.signal_start("list");
        }
        if self.signal.working == Some("list") {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("signal_looking"));
            });
        }
        if let Some(list) = self.signal.devices.clone() {
            if list.is_empty() {
                callout(ui, &self.t("signal_none"), &self.t("signal_none_why"));
            }
            for (i, d) in list.iter().enumerate() {
                let sel = self.signal.chosen == Some(i);
                if choice_row(ui, sel, d, "").clicked() {
                    self.signal.chosen = Some(i);
                }
            }
        }
        // 3. Read.
        if self.signal.chosen.is_some() {
            ui.add_space(8.0);
            if theme::primary_button(
                ui,
                &self.t("btn_signal_read"),
                !self.is_busy() && !self.signal.busy(),
            )
            .clicked()
            {
                self.signal_start("read");
            }
        }
        if self.signal.working == Some("read") {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("signal_reading"));
            });
        }
        if let Some(e) = self.signal.error.clone() {
            callout(ui, &self.t("signal_failed"), &e);
        }
        if let Some(f) = self.signal.result.clone() {
            self.signal_result(ui, &f);
        }
        ui.add_space(8.0);
        meta(ui, &self.t("signal_limits"));
    }

    fn signal_result(&mut self, ui: &mut Ui, f: &Findings) {
        ui.add_space(12.0);
        let vars = [
            ("black", format!("{:.0}", f.black)),
            ("white", format!("{:.0}", f.white)),
        ];
        let (key, ok) = match f.range {
            Range::Video | Range::Full if !f.ok() => ("signal_cut", false),
            Range::Video => ("signal_video", true),
            Range::Full => ("signal_full", true),
            Range::Odd => ("signal_odd", false),
            Range::NotWedge => ("signal_not_wedge", false),
        };
        status(ui, ok, &self.tf(key, &vars));
        quiet(ui, &self.tf(&format!("{key}_why"), &vars));
        if f.crushed {
            status(ui, false, &self.t("signal_crushed"));
            quiet(ui, &self.t("signal_crushed_why"));
        }
        if f.clipped {
            status(ui, false, &self.t("signal_clipped"));
            quiet(ui, &self.t("signal_clipped_why"));
        }
        if f.less_certain {
            meta(ui, &self.t("signal_less_certain"));
        }
        ui.add_space(8.0);
        let rate = f.fps.map_or(String::new(), |r| format!(", {r:.0} fps"));
        body(
            ui,
            &self.tf(
                "signal_arrives",
                &[
                    ("w", f.size.0.to_string()),
                    ("h", f.size.1.to_string()),
                    ("format", f.format.clone()),
                    ("rate", rate),
                ],
            ),
        );
        // The steps as the device delivered them: one block each, in the grey that was read.
        ui.add_space(8.0);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), egui::Sense::hover());
        let n = f.rows.len().max(1) as f32;
        for (i, r) in f.rows.iter().enumerate() {
            let x0 = rect.left() + w * i as f32 / n;
            let g = r.read.round().clamp(0.0, 255.0) as u8;
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(x0, rect.top()), pos2(x0 + w / n, rect.bottom())),
                0.0,
                Color32::from_gray(g),
            );
        }
        if disclosure(ui, self.signal.numbers_open, &self.t("signal_numbers")).clicked() {
            self.signal.numbers_open = !self.signal.numbers_open;
        }
        if self.signal.numbers_open {
            quiet(ui, &self.t("signal_numbers_head"));
            egui::Grid::new("signal_numbers")
                .num_columns(4)
                .spacing([16.0, 2.0])
                .show(ui, |ui| {
                    for r in &f.rows {
                        ui.monospace(format!("{:>3}", r.code));
                        ui.monospace(format!("{:>3.0}", r.read));
                        ui.monospace(format!("{:>3.0}", r.if_full));
                        ui.monospace(format!("{:>3.0}", r.if_video));
                        ui.end_row();
                    }
                });
        }
    }
}

/// Paint the wedge's bars on a whole screen (full-range codes), for the overlay.
pub fn paint_wedge(painter: &egui::Painter, r: Rect, codes: &[u32]) {
    let n = codes.len().max(1) as f32;
    for (i, c) in codes.iter().enumerate() {
        let x0 = r.left() + r.width() * i as f32 / n;
        let x1 = r.left() + r.width() * (i + 1) as f32 / n;
        painter.rect_filled(
            Rect::from_min_max(pos2(x0, r.top()), pos2(x1, r.bottom())),
            0.0,
            Color32::from_gray((*c).min(255) as u8),
        );
    }
}
