//! Television mode: pick the TV and read what the library says about it, show patches from this computer or from a USB
//! stick, check the HDMI range and 4:4:4, steer the white balance with arrows from live readings, and (optional) see what
//! network control would read and change. The numbers are in `data/patterns.toml` and `data/tv.toml`, the words in
//! `data/ui/en.toml`. This build never sends anything to a television: the control step shows a dry run.

use super::{
    App, Overlay, OverlayKind,
    theme::{
        self, body, callout, choice_row, disclosure, meta, palette_of, quiet, section, status,
        tick_row, value_row,
    },
};
use crate::{
    data,
    jobs::{Job, Request},
    library, paths, sys,
    tv::{
        config::{self as tvc, Config, Patterns},
        guide::{Guide, guide},
        live::LiveSpot,
        patterns::{self as pat, PackReport},
        session::{self, Flags},
        wb::{self, Advice, Channel, Dir, Light, Range, Size},
    },
};
use eframe::egui::{self, Color32, Shape, Ui, pos2, vec2};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, channel},
    },
};

/// What the next colorimeter result is for.
#[derive(Debug, Clone)]
pub enum Pending {
    Range,
    /// Grey steps (percent times ten), in the order asked.
    Steps(Vec<i64>),
}

/// The files of a finished pattern pack, for the screen.
#[derive(Debug, Clone)]
pub struct PackInfo {
    pub folder: PathBuf,
    pub stills: usize,
    pub video: Option<String>,
    pub video_note: Option<String>,
    pub app_folder: Option<PathBuf>,
}

pub struct Tv {
    pub cfg: Option<Config>,
    pub pat: Option<Patterns>,
    pub filter: String,
    pub chosen: Option<String>,
    pub guide: Option<Guide>,
    /// The computer's screen that is the TV (an HDMI connection), when there is one.
    pub screen: Option<usize>,
    pub size: String,
    pub video: bool,
    pub pack: Option<Result<PackInfo, String>>,
    pack_rx: Option<Receiver<Result<(PackReport, usize), String>>>,
    pub steps: Vec<pat::Step>,
    pub menu: Option<String>,
    pub step_i: usize,
    /// Patches come from this computer (true) or from the stick or the TV itself (false).
    pub from_pc: bool,
    /// Readings of grey steps, XYZ in cd/m2, by percent times ten.
    pub readings: BTreeMap<i64, [f64; 3]>,
    pub pending: Option<Pending>,
    pub live: bool,
    pub spot: Arc<Mutex<Option<LiveSpot>>>,
    pub range: Option<Range>,
    pub range_readings: Vec<(u32, f64)>,
    pub chroma: Option<bool>,
    pub plan: Option<Result<session::Summary, String>>,
    pub open: BTreeSet<&'static str>,
    pub done: BTreeSet<String>,
    pub error: Option<String>,
}

impl Tv {
    pub fn load(warn: &mut Vec<String>) -> Tv {
        let mut keep = |e: anyhow::Error| warn.push(format!("{e:#}"));
        let cfg = tvc::config().map_err(&mut keep).ok();
        let pat = tvc::patterns().map_err(&mut keep).ok();
        let steps = pat.as_ref().map(pat::plan).unwrap_or_default();
        Tv {
            size: pat
                .as_ref()
                .map(|p| p.default_resolution.clone())
                .unwrap_or_default(),
            cfg,
            pat,
            filter: String::new(),
            chosen: None,
            guide: None,
            screen: None,
            video: true,
            pack: None,
            pack_rx: None,
            steps,
            menu: None,
            step_i: 0,
            from_pc: true,
            readings: BTreeMap::new(),
            pending: None,
            live: false,
            spot: Arc::new(Mutex::new(None)),
            range: None,
            range_readings: Vec::new(),
            chroma: None,
            plan: None,
            open: BTreeSet::new(),
            done: BTreeSet::new(),
            error: None,
        }
    }

    /// Stop the colorimeter session that stays open for the live meter.
    pub fn stop_spot(&mut self) {
        self.live = false;
        if let Ok(mut g) = self.spot.lock()
            && let Some(s) = g.take()
        {
            s.stop();
        }
    }

    fn key(ire: f64) -> i64 {
        (ire * 10.0).round() as i64
    }

    /// The grey steps of the chosen menu, black first and brightest after it, then down.
    pub fn menu_steps(&self) -> Vec<f64> {
        let (Some(p), Some(m)) = (&self.pat, &self.menu) else {
            return Vec::new();
        };
        let mut v: Vec<f64> = p.menu.get(m).map(|x| x.points.clone()).unwrap_or_default();
        v.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        let mut out = vec![0.0];
        out.extend(v);
        out
    }

    pub fn advice(&self, ire: f64) -> Option<Advice> {
        let p = self.pat.as_ref()?;
        let xyz = *self.readings.get(&Tv::key(ire))?;
        let white = self.readings.get(&1000)?[1];
        let black = self.readings.get(&0).map_or(0.0, |b| b[1]);
        Some(wb::advise(
            &p.meter,
            xyz,
            ire,
            &crate::argyll::Curve::Bt1886(p.meter.gamma),
            white,
            black,
        ))
    }
}

/// A filled triangle: up (raise it), down (lower it) or a flat bar (leave it).
fn arrow(ui: &mut Ui, dir: Dir, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
    let c = r.center();
    let pts = match dir {
        Dir::Up => vec![
            pos2(c.x, r.top() + 2.0),
            pos2(r.right() - 2.0, r.bottom() - 3.0),
            pos2(r.left() + 2.0, r.bottom() - 3.0),
        ],
        Dir::Down => vec![
            pos2(c.x, r.bottom() - 2.0),
            pos2(r.right() - 2.0, r.top() + 3.0),
            pos2(r.left() + 2.0, r.top() + 3.0),
        ],
        Dir::Hold => vec![
            pos2(r.left() + 3.0, c.y - 2.0),
            pos2(r.right() - 3.0, c.y - 2.0),
            pos2(r.right() - 3.0, c.y + 2.0),
            pos2(r.left() + 3.0, c.y + 2.0),
        ],
    };
    ui.painter()
        .add(Shape::convex_polygon(pts, color, egui::Stroke::NONE));
}

/// Paint the full-chroma check: one-pixel stripes of two colours across the middle of the screen.
pub fn paint_chroma(
    p: &egui::Painter,
    r: egui::Rect,
    scale: f32,
    fg: [u8; 3],
    bg: [u8; 3],
    px: u32,
) {
    let stripe = px.max(1) as f32 / scale.max(0.5);
    let (x0, x1) = (r.left() + r.width() * 0.25, r.left() + r.width() * 0.75);
    let (y0, y1) = (r.top() + r.height() * 0.25, r.top() + r.height() * 0.75);
    let col = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let n = ((x1 - x0) / stripe) as usize;
    for i in 0..n {
        let x = x0 + i as f32 * stripe;
        p.rect_filled(
            egui::Rect::from_min_max(pos2(x, y0), pos2(x + stripe, y1)),
            0.0,
            col(if i % 2 == 0 { fg } else { bg }),
        );
    }
}

impl App {
    fn tv_t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.tf(key, vars)
    }

    /// A screenshot run only: `MC_SHOT_TV` picks the first LG model and fills the meter with made-up readings, so the
    /// pictures show the steps with data. Nothing is measured and nothing is sent anywhere.
    fn tv_shot_demo(&mut self) {
        if self.shot.is_none() || std::env::var("MC_SHOT_TV").is_err() {
            return;
        }
        // The first screen the measuring tool matched stands in for the TV, so the "from this computer" part is drawn.
        if std::env::var("MC_SHOT_TV_SCREEN").is_ok()
            && self.tv.screen.is_none()
            && self.detected
            && !self.displays.is_empty()
        {
            self.tv.screen = Some(0);
            self.tv.from_pc = true;
            self.tv.range = Some(Range::Crushed);
        }
        if self.tv.chosen.is_some() {
            return;
        }
        self.goal = Some("tv".into());
        let lib = data::library();
        if let Some(m) = lib
            .tv_models()
            .into_iter()
            .find(|m| m.slug.contains("lg-tv/oled-c4"))
        {
            let slug = m.slug.clone();
            self.tv_choose(&slug);
        }
        let steps = self.tv.menu_steps();
        // A TV a little green and blue at the dark end, a little red at the bright end.
        for (i, ire) in steps.iter().enumerate() {
            let y = if *ire <= 0.0 {
                0.05
            } else {
                120.0 * (ire / 100.0).powf(2.4)
            };
            let xy = [
                0.3127 + 0.0035 - 0.0009 * i as f64,
                0.3290 + 0.0007 * (i as f64 - 3.0),
            ];
            self.tv
                .readings
                .insert(Tv::key(*ire), wb::xyz_of(xy, y.max(0.05)));
        }
        self.tv.step_i = 1.min(steps.len().saturating_sub(1));
        self.tv.range = Some(Range::Agrees);
        self.tv.chroma = Some(true);
        self.tv.pack = Some(Ok(PackInfo {
            folder: paths::displays_dir()
                .join(self.tv_folder_name())
                .join("Patterns")
                .join("Full HD"),
            stills: self.tv.steps.len(),
            video: Some("Rec709 patterns Full HD.mp4".into()),
            video_note: None,
            app_folder: None,
        }));
    }

    /// A screen whose correction is only a curve this computer applies (small, or on a panel the library lists).
    pub(super) fn curve_only(&self, i: usize) -> bool {
        let Some(d) = self.displays.get(i) else {
            return false;
        };
        data::is_small_display(&d.d)
            || self
                .monitor_of(i)
                .is_some_and(|m| data::library().is_curve_only(&m.slug))
    }

    fn tv_choose(&mut self, slug: &str) {
        let lib = data::library();
        let (Some(m), Some(cfg), Some(pat)) = (lib.model(slug), &self.tv.cfg, &self.tv.pat) else {
            return;
        };
        let g = guide(m, cfg, pat);
        self.tv.menu = g
            .menus
            .last()
            .cloned()
            .or_else(|| pat.menu.keys().next().cloned());
        self.tv.guide = Some(g);
        self.tv.chosen = Some(slug.to_string());
        self.tv.readings.clear();
        self.tv.step_i = 0;
        self.tv.plan = None;
    }

    /// The correction file of the chosen TV's panel, when the library lists one that is on the stick.
    fn tv_ccss(&self) -> Option<PathBuf> {
        let lib = data::library();
        let m = lib.model(self.tv.chosen.as_deref()?)?;
        let p = lib.panels.get(&m.panel)?;
        p.ccss_files
            .iter()
            .map(|f| library::ccss_dir().join(f))
            .find(|f| f.is_file())
    }

    fn tv_unit(&self) -> Option<crate::jobs::Unit> {
        let i = self
            .tv
            .screen
            .or_else(|| (!self.displays.is_empty()).then_some(0))?;
        let mut u = self.unit(i);
        if let Some(c) = self.tv_ccss() {
            u.ccss = Some(c);
            u.observer = self.observer_flag(u.ccss.as_deref());
        }
        Some(u)
    }

    fn tv_read(&mut self, ires: Vec<f64>) {
        self.tv.error = None;
        let Some(unit) = self.tv_unit() else {
            self.tv.error = Some(self.t("tv_no_screen"));
            return;
        };
        let Some(scale) = self.tv.pat.as_ref().map(|p| p.window.argyll_scale()) else {
            return;
        };
        self.tv.pending = Some(Pending::Steps(ires.iter().map(|i| Tv::key(*i)).collect()));
        if self.tv.from_pc && self.tv.screen.is_some() {
            let rgbs = ires.iter().map(|i| [*i; 3]).collect();
            self.spawn(Request::TvPatches { unit, rgbs, scale });
        } else {
            self.spawn(Request::TvSpot {
                unit,
                slot: self.tv.spot.clone(),
            });
        }
    }

    fn tv_read_range(&mut self) {
        self.tv.error = None;
        // Only the screen the person picked (and the measuring tool matched) may show the patches.
        if self.tv.screen.is_none() {
            self.tv.error = Some(self.t("tv_no_screen"));
            return;
        }
        let (Some(unit), Some(p)) = (self.tv_unit(), self.tv.pat.as_ref()) else {
            self.tv.error = Some(self.t("tv_no_screen"));
            return;
        };
        let rgbs = p
            .range
            .codes
            .iter()
            .map(|c| [f64::from(*c) / 2.55; 3])
            .collect();
        let scale = p.window.argyll_scale();
        self.tv.pending = Some(Pending::Range);
        self.spawn(Request::TvPatches { unit, rgbs, scale });
    }

    /// The colorimeter's answer.
    pub(super) fn on_tv(&mut self, xyz: Vec<[f64; 3]>) {
        match self.tv.pending.take() {
            Some(Pending::Range) => {
                if let Some(p) = &self.tv.pat {
                    self.tv.range_readings = p
                        .range
                        .codes
                        .iter()
                        .zip(&xyz)
                        .map(|(c, v)| (*c, v[1]))
                        .collect();
                    self.tv.range = Some(wb::range_verdict(&p.range, &self.tv.range_readings));
                }
            }
            Some(Pending::Steps(keys)) => {
                for (k, v) in keys.into_iter().zip(xyz) {
                    self.tv.readings.insert(k, v);
                }
            }
            None => {}
        }
    }

    pub(super) fn tv_on_error(&mut self, e: String) {
        self.tv.live = false;
        self.tv.pending = None;
        self.tv.error = Some(e);
    }

    /// Called every frame on the TV screens: a pattern pack that finished, and the live meter's next reading.
    fn tv_poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.tv.pack_rx
            && let Ok(r) = rx.try_recv()
        {
            self.tv.pack = Some(match r {
                Ok((rep, _)) => Ok(PackInfo {
                    folder: rep.folder,
                    stills: rep.stills,
                    video: rep
                        .video
                        .as_ref()
                        .and_then(|v| v.file_name())
                        .map(|n| n.to_string_lossy().into_owned()),
                    video_note: rep.video_note,
                    app_folder: rep.app_folder,
                }),
                Err(e) => Err(e),
            });
            self.tv.pack_rx = None;
        }
        if self.tv.pack_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        if self.tv.live && !self.is_busy() && self.pos.step == "tv_meter" && !self.tv.from_pc {
            let ire = self.tv.menu_steps().get(self.tv.step_i).copied();
            if let Some(i) = ire {
                self.tv_read(vec![i]);
            }
        }
    }

    /// The TV's folder under `Displays/`: the library's friendly name, safe on Windows and macOS.
    fn tv_folder_name(&self) -> String {
        let nm = crate::naming::Naming::load();
        let name = self
            .tv
            .chosen
            .as_deref()
            .and_then(|s| data::library().model(s))
            .map_or_else(
                || "TV".to_string(),
                |x| nm.friendly_tv(&x.slug, &x.brand, &x.model),
            );
        nm.safe(&name)
    }

    fn tv_write_pack(&mut self) {
        let (Some(p), Some(_)) = (self.tv.pat.clone(), self.tv.chosen.clone()) else {
            return;
        };
        let out = paths::displays_dir().join(self.tv_folder_name());
        let (size, video) = (self.tv.size.clone(), self.tv.video);
        let (tx, rx) = channel();
        self.tv.pack_rx = Some(rx);
        self.tv.pack = None;
        let app_src = paths::data_dir().join("tv").join("apps").join("patch-web");
        std::thread::spawn(move || {
            let r = pat::write_pack(&p, &out, &size, video, Some(&app_src))
                .map(|rep| {
                    let n = rep.stills;
                    (rep, n)
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
        });
    }

    // ---- 1. the TV ----------------------------------------------------------------------------------------------

    pub(super) fn s_tv_setup(&mut self, ui: &mut Ui) {
        self.tv_shot_demo();
        self.head(ui, "tv_setup");
        let lib = data::library();
        let tvs = lib.tv_models();
        let (label, hint) = (self.t("tv_filter_label"), self.t("tv_filter_hint"));
        ui.horizontal(|ui| {
            ui.label(label);
            ui.add(
                egui::TextEdit::singleline(&mut self.tv.filter)
                    .hint_text(hint)
                    .desired_width(240.0),
            );
        });
        let f = self.tv.filter.to_lowercase();
        let shown: Vec<_> = tvs
            .iter()
            .filter(|m| {
                f.is_empty()
                    || m.brand.to_lowercase().contains(&f)
                    || m.model.to_lowercase().contains(&f)
                    || m.aliases.iter().any(|a| a.to_lowercase().contains(&f))
            })
            .take(if f.is_empty() { 6 } else { 12 })
            .collect();
        if shown.is_empty() {
            quiet(ui, &self.t("tv_none_found"));
        }
        let mut pick = None;
        for m in &shown {
            let sel = self.tv.chosen.as_deref() == Some(m.slug.as_str());
            let control = self
                .tv
                .cfg
                .as_ref()
                .and_then(|c| c.brand_of(&m.brand))
                .map_or(self.t("tv_control_none"), |_| self.t("tv_control_has"));
            // The library's long names (model codes in brackets, "A / B / C" lists) are cut to the name people know.
            let name = crate::naming::Naming::load().friendly_tv(&m.slug, &m.brand, &m.model);
            let name: String = if name.chars().count() > 36 {
                format!("{}...", name.chars().take(34).collect::<String>())
            } else {
                name
            };
            if choice_row(ui, sel, &name, &control).clicked() {
                pick = Some(m.slug.clone());
            }
        }
        if f.is_empty() && tvs.len() > shown.len() {
            meta(
                ui,
                &self.tv_t("tv_more", &[("n", (tvs.len() - shown.len()).to_string())]),
            );
        }
        if let Some(s) = pick {
            self.tv_choose(&s);
        }
        if let Some(g) = self.tv.guide.clone() {
            self.tv_guide_card(ui, &g);
        }
        section(ui, &self.t("tv_screen_title"));
        body(ui, &self.t("tv_screen_body"));
        let mut screen = self.tv.screen;
        for i in 0..self.displays.len() {
            let d = &self.displays[i].d;
            let size = data::display_inches(d).map_or(String::new(), |n| format!("{n:.0} inch, "));
            let label = format!("{}   {}", i + 1, d.name);
            let desc = format!("{size}{} x {}", d.width, d.height);
            if self.displays[i].argyll_no.is_none() {
                // The measuring tool did not list this screen at the same place: reading it could hit another one.
                body(ui, &label);
                callout(
                    ui,
                    &self.t("screens_unmatched"),
                    &self.t("screens_unmatched_fix"),
                );
                if screen == Some(i) {
                    screen = None;
                }
                continue;
            }
            if choice_row(ui, screen == Some(i), &label, &desc).clicked() {
                screen = Some(i);
            }
            if self.curve_only(i) {
                ui.indent(("small", i), |ui| {
                    callout(
                        ui,
                        &self.t("small_curve_only"),
                        &self.t("small_curve_only_why"),
                    )
                });
            }
        }
        if choice_row(
            ui,
            screen.is_none(),
            &self.t("tv_screen_none"),
            &self.t("tv_screen_none_desc"),
        )
        .clicked()
        {
            screen = None;
        }
        self.tv.screen = screen;
        self.tv.from_pc = screen.is_some();
    }

    fn tv_guide_card(&mut self, ui: &mut Ui, g: &Guide) {
        section(ui, &self.t("tv_guide_title"));
        if let Some(b) = &g.best {
            value_row(ui, &self.t("tv_g_best"), "", b);
        }
        if !g.avoid.is_empty() {
            value_row(ui, &self.t("tv_g_avoid"), "", &g.avoid.join(", "));
        }
        for l in g.lines.iter().filter(|l| !l.text.is_empty()) {
            value_row(ui, &self.t(&l.label), "", &l.text);
        }
        if g.menus.is_empty() {
            meta(ui, &self.t("tv_menus_unknown"));
        } else if let Some(p) = &self.tv.pat {
            let names: Vec<String> = g
                .menus
                .iter()
                .filter_map(|m| p.menu.get(m).map(|x| x.name.clone()))
                .collect();
            meta(
                ui,
                &self.tv_t("tv_menus_said", &[("menus", names.join(", "))]),
            );
        }
        if !g.not_checked.is_empty()
            && disclosure(
                ui,
                self.tv.open.contains("unchecked"),
                &self.tv_t("tv_unchecked", &[("n", g.not_checked.len().to_string())]),
            )
            .clicked()
        {
            toggle(&mut self.tv.open, "unchecked");
        }
        if self.tv.open.contains("unchecked") {
            for n in &g.not_checked {
                quiet(ui, n);
            }
        }
        if !g.sources.is_empty()
            && disclosure(ui, self.tv.open.contains("sources"), &self.t("tv_sources")).clicked()
        {
            toggle(&mut self.tv.open, "sources");
        }
        if self.tv.open.contains("sources") {
            for s in &g.sources {
                meta(ui, s);
            }
        }
    }

    // ---- 2. patterns ----------------------------------------------------------------------------------------------

    pub(super) fn s_tv_patterns(&mut self, ui: &mut Ui) {
        self.tv_shot_demo();
        self.tv_poll(ui.ctx());
        self.head(ui, "tv_patterns");
        let busy = self.is_busy();
        if let Some(e) = self.tv.error.clone() {
            callout(ui, &e, "");
        }
        if let Some(i) = self.tv.screen {
            section(ui, &self.t("tv_pc_title"));
            body(
                ui,
                &self.tv_t(
                    "tv_pc_body",
                    &[
                        ("name", self.displays[i].friendly.clone()),
                        (
                            "pct",
                            format!(
                                "{:.0}",
                                self.tv.pat.as_ref().map_or(10.0, |p| p.window.percent)
                            ),
                        ),
                    ],
                ),
            );
            if self.tv.pending.is_some() && self.busy == Some(Job::Tv) {
                ui.horizontal(|ui| {
                    ui.spinner();
                    quiet(ui, &self.t("tv_reading"));
                });
            }
            ui.horizontal_wrapped(|ui| {
                if theme::secondary_button(ui, &self.t("btn_tv_range"), !busy).clicked() {
                    self.tv_read_range();
                }
                if theme::secondary_button(ui, &self.t("btn_tv_444"), !busy).clicked() {
                    self.tv.chroma = None;
                    self.overlays.retain(|o| o.kind != OverlayKind::Chroma);
                    self.overlays.push(Overlay {
                        idx: i,
                        kind: OverlayKind::Chroma,
                        until: None,
                    });
                }
            });
            if let Some(r) = self.tv.range {
                status(ui, r == Range::Agrees, &self.t(r.key()));
                if matches!(r, Range::Crushed | Range::Lifted)
                    && let Some(text) = self.tv_range_fix()
                {
                    quiet(ui, &text);
                }
            }
            if self.overlays.iter().any(|o| o.kind == OverlayKind::Chroma) {
                callout(ui, &self.t("tv_444_ask"), &self.t("tv_444_ask_why"));
                ui.horizontal(|ui| {
                    if theme::secondary_button(ui, &self.t("btn_tv_sharp"), true).clicked() {
                        self.tv.chroma = Some(true);
                        self.overlays.retain(|o| o.kind != OverlayKind::Chroma);
                    }
                    if theme::secondary_button(ui, &self.t("btn_tv_smeared"), true).clicked() {
                        self.tv.chroma = Some(false);
                        self.overlays.retain(|o| o.kind != OverlayKind::Chroma);
                    }
                });
            }
            if let Some(c) = self.tv.chroma {
                status(ui, c, &self.t(if c { "tv_444_ok" } else { "tv_444_bad" }));
                if !c && let Some(t) = self.tv_444_fix() {
                    quiet(ui, &t);
                }
            }
        }
        section(ui, &self.t("tv_usb_title"));
        body(ui, &self.t("tv_usb_body"));
        if let Some(p) = self.tv.pat.clone() {
            for r in &p.resolution {
                if choice_row(
                    ui,
                    self.tv.size == r.name,
                    &r.name,
                    &format!("{} x {}", r.width, r.height),
                )
                .clicked()
                {
                    self.tv.size = r.name.clone();
                }
            }
        }
        let mut v = self.tv.video;
        if tick_row(
            ui,
            &mut v,
            &self.t("tv_video_tick"),
            &self.t("tv_video_tick_desc"),
        )
        .changed()
        {
            self.tv.video = v;
        }
        let writing = self.tv.pack_rx.is_some();
        if writing {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("tv_pack_writing"));
            });
        }
        if theme::secondary_button(
            ui,
            &self.t("btn_tv_pack"),
            !writing && self.tv.chosen.is_some(),
        )
        .clicked()
        {
            self.tv_write_pack();
        }
        match self.tv.pack.clone() {
            Some(Ok(info)) => {
                status(
                    ui,
                    true,
                    &self.tv_t(
                        "tv_pack_done",
                        &[
                            ("n", info.stills.to_string()),
                            ("size", self.tv.size.clone()),
                        ],
                    ),
                );
                meta(ui, &info.folder.display().to_string());
                if let Some(v) = &info.video {
                    meta(ui, &self.tv_t("tv_video_done", &[("file", v.clone())]));
                }
                if let Some(n) = &info.video_note
                    && info.video.is_none()
                {
                    callout(ui, &self.t("tv_video_none"), n);
                }
                if let Some(a) = &info.app_folder {
                    meta(
                        ui,
                        &self.tv_t("tv_app_done", &[("folder", a.display().to_string())]),
                    );
                }
                if theme::secondary_button(ui, &self.t("btn_open_folder"), true).clicked() {
                    let _ = sys::open_path(&info.folder);
                }
            }
            Some(Err(e)) => callout(ui, &self.t("tv_pack_failed"), &e),
            None => {}
        }
        if disclosure(
            ui,
            self.tv.open.contains("remote"),
            &self.t("tv_remote_title"),
        )
        .clicked()
        {
            toggle(&mut self.tv.open, "remote");
        }
        if self.tv.open.contains("remote") {
            body(ui, &self.t("tv_remote_hint"));
            for s in &self.tv.steps {
                let note = s.note.as_deref().map(|k| self.t(k)).unwrap_or_default();
                value_row(ui, &format!("{:02}", s.index), &s.label, &note);
            }
        }
    }

    /// What to do about a range mismatch, from the TV's own library notes.
    fn tv_range_fix(&self) -> Option<String> {
        let g = self.tv.guide.as_ref()?;
        let l = g.lines.iter().find(|l| l.label == "tv_g_range")?;
        Some(self.tv_t("tv_range_fix", &[("text", l.text.clone())]))
    }

    fn tv_444_fix(&self) -> Option<String> {
        let g = self.tv.guide.as_ref()?;
        let l = g
            .lines
            .iter()
            .find(|l| l.label == "tv_g_pc" || l.label == "tv_g_444")?;
        Some(self.tv_t("tv_444_fix", &[("text", l.text.clone())]))
    }

    // ---- 3. the white-balance meter ---------------------------------------------------------------------------------

    pub(super) fn s_tv_meter(&mut self, ui: &mut Ui) {
        self.tv_shot_demo();
        self.tv_poll(ui.ctx());
        self.head(ui, "tv_meter");
        let busy = self.is_busy();
        if let Some(e) = self.tv.error.clone() {
            callout(ui, &e, "");
        }
        let Some(p) = self.tv.pat.clone() else { return };
        let menus: Vec<(String, String)> = {
            let said = self
                .tv
                .guide
                .as_ref()
                .map(|g| g.menus.clone())
                .unwrap_or_default();
            let mut all: Vec<(String, String, usize)> = p
                .menu
                .iter()
                .map(|(k, m)| (k.clone(), m.name.clone(), m.points.len()))
                .collect();
            all.sort_by_key(|m| m.2);
            all.into_iter()
                .filter(|m| said.is_empty() || said.contains(&m.0))
                .map(|m| (m.0, m.1))
                .collect()
        };
        for (id, name) in &menus {
            if choice_row(
                ui,
                self.tv.menu.as_deref() == Some(id.as_str()),
                name,
                &self.t(&format!("tv_menu_{id}")),
            )
            .clicked()
            {
                self.tv.menu = Some(id.clone());
                self.tv.step_i = 0;
                self.tv.readings.clear();
            }
        }
        let steps = self.tv.menu_steps();
        if steps.is_empty() {
            return;
        }
        let i = self.tv.step_i.min(steps.len() - 1);
        let ire = steps[i];
        section(ui, &self.t("tv_meter_where"));
        let src_pc = self.tv.screen.is_some();
        if src_pc {
            ui.horizontal(|ui| {
                if choice_row(ui, self.tv.from_pc, &self.t("tv_src_pc"), "").clicked() {
                    self.tv.from_pc = true;
                }
            });
            if choice_row(ui, !self.tv.from_pc, &self.t("tv_src_stick"), "").clicked() {
                self.tv.from_pc = false;
            }
        }
        // What the person does for this step.
        let name = if ire <= 0.0 {
            self.t("tv_black")
        } else {
            self.tv_t("tv_grey", &[("ire", format!("{ire:.0}"))])
        };
        body(
            ui,
            &self.tv_t(
                "tv_step_now",
                &[
                    ("n", (i + 1).to_string()),
                    ("total", steps.len().to_string()),
                    ("name", name.clone()),
                ],
            ),
        );
        if !self.tv.from_pc || !src_pc {
            if let Some(s) = self.tv.steps.iter().find(|s| {
                s.ire.is_some_and(|x| (x - ire).abs() < 0.01)
                    && matches!(s.shape, pat::Shape::Window(_) | pat::Shape::Field(_))
            }) {
                meta(ui, &self.tv_t("tv_show_file", &[("file", s.file.clone())]));
            }
        } else {
            meta(ui, &self.t("tv_pc_shows"));
        }
        if self.busy == Some(Job::Tv) {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("tv_reading"));
            });
        }
        ui.horizontal_wrapped(|ui| {
            if theme::secondary_button(ui, &self.t("btn_tv_prev"), i > 0 && !busy).clicked() {
                self.tv.step_i = i - 1;
            }
            if theme::primary_button(ui, &self.t("btn_tv_read"), !busy).clicked() {
                self.tv_read(vec![ire]);
            }
            if theme::secondary_button(ui, &self.t("btn_tv_next"), i + 1 < steps.len() && !busy)
                .clicked()
            {
                self.tv.step_i = i + 1;
            }
        });
        if self.tv.from_pc && src_pc {
            if theme::secondary_button(ui, &self.t("btn_tv_read_all"), !busy).clicked() {
                self.tv_read(steps.clone());
            }
        } else {
            let mut live = self.tv.live;
            if tick_row(
                ui,
                &mut live,
                &self.t("tv_live_tick"),
                &self.t("tv_live_tick_desc"),
            )
            .changed()
            {
                self.tv.live = live;
                if !live {
                    self.tv.stop_spot();
                }
            }
        }
        self.tv_advice_card(ui, &steps, ire);
    }

    fn tv_advice_card(&self, ui: &mut Ui, steps: &[f64], ire: f64) {
        let pal = palette_of(ui);
        if !self.tv.readings.contains_key(&1000) {
            quiet(ui, &self.t("tv_need_white"));
        }
        let Some(a) = self.tv.advice(ire) else {
            if self.tv.readings.contains_key(&Tv::key(ire)) {
                quiet(ui, &self.t("tv_need_white"));
            }
            return;
        };
        section(ui, &self.t("tv_arrows_title"));
        for r in &a.arrows {
            let (key, col) = match r.channel {
                Channel::Red => ("tv_red", Color32::from_rgb(0xc0, 0x30, 0x30)),
                Channel::Green => ("tv_green", Color32::from_rgb(0x20, 0x90, 0x40)),
                Channel::Blue => ("tv_blue", Color32::from_rgb(0x30, 0x60, 0xc0)),
            };
            ui.horizontal(|ui| {
                arrow(ui, r.dir, if r.dir == Dir::Hold { pal.text3 } else { col });
                let w = match r.dir {
                    Dir::Up => self.tv_t(
                        "tv_arrow_up",
                        &[("name", self.t(key)), ("size", self.t(r.size.key()))],
                    ),
                    Dir::Down => self.tv_t(
                        "tv_arrow_down",
                        &[("name", self.t(key)), ("size", self.t(r.size.key()))],
                    ),
                    Dir::Hold => self.tv_t("tv_arrow_hold", &[("name", self.t(key))]),
                };
                body(ui, &w);
            });
        }
        let (lk, ld) = match a.light {
            Light::Right => ("tv_light_right", Dir::Hold),
            Light::TooBright => ("tv_light_too_bright", Dir::Down),
            Light::TooDark => ("tv_light_too_dark", Dir::Up),
        };
        ui.horizontal(|ui| {
            arrow(ui, ld, pal.text3);
            body(ui, &self.t(lk));
        });
        if a.colour_right {
            status(ui, true, &self.t("tv_colour_right"));
        } else if let (Some(m), Some(p)) = (self.tv.menu.as_ref(), self.tv.pat.as_ref())
            && let Some(menu) = p.menu.get(m)
        {
            let c = match wb::control_for(m, &menu.points, ire) {
                wb::Control::Gain => self.t("tv_menu_gain"),
                wb::Control::Offset => self.t("tv_menu_offset"),
                wb::Control::Point(x) => self.tv_t("tv_menu_point", &[("ire", format!("{x:.0}"))]),
            };
            quiet(
                ui,
                &self.tv_t(
                    "tv_adjust_in",
                    &[("menu", menu.name.clone()), ("control", c)],
                ),
            );
        }
        // The steps read so far, each with its verdict in words as well as colour.
        ui.add_space(8.0);
        for s in steps.iter().filter(|s| **s > 0.0) {
            if let Some(a) = self.tv.advice(*s) {
                let off = a.arrows.iter().map(|r| r.size).max_by_key(|s| match s {
                    Size::Right => 0,
                    Size::Little => 1,
                    Size::Some => 2,
                    Size::Lot => 3,
                });
                let ok = a.colour_right;
                let text = if ok {
                    self.tv_t("tv_step_ok", &[("ire", format!("{s:.0}"))])
                } else {
                    self.tv_t(
                        "tv_step_off",
                        &[
                            ("ire", format!("{s:.0}")),
                            ("size", self.t(off.map_or("tv_size_right", Size::key))),
                        ],
                    )
                };
                status(ui, ok, &text);
            }
        }
    }

    // ---- 4. network control (optional, a dry run here) --------------------------------------------------------------

    pub(super) fn s_tv_control(&mut self, ui: &mut Ui) {
        self.tv_shot_demo();
        self.head(ui, "tv_control");
        let Some(cfg) = self.tv.cfg.clone() else {
            return;
        };
        let brand = self.tv.guide.as_ref().and_then(|g| g.control.clone());
        let Some(id) = brand else {
            callout(
                ui,
                &self.t("tv_control_none_title"),
                &self.t("tv_control_none_why"),
            );
            return;
        };
        let Some(b) = cfg.brand.get(&id).cloned() else {
            return;
        };
        callout(
            ui,
            &self.t("tv_control_dry_title"),
            &self.t("tv_control_dry_why"),
        );
        section(
            ui,
            &self.tv_t("tv_needs_title", &[("brand", b.name.clone())]),
        );
        for n in &b.needs {
            body(ui, &self.t(n));
        }
        if theme::secondary_button(ui, &self.t("btn_tv_preview"), true).clicked()
            || (self.shot.is_some() && self.tv.plan.is_none())
        {
            let work = self.session_dir.join("tv-dry-run");
            // The plan switches off the processing the library says to switch off while measuring.
            let changes: Vec<(String, String)> = b
                .setting
                .iter()
                .filter(|s| s.group == "Processing" && s.values.iter().any(|v| v == "off"))
                .map(|s| (s.id.clone(), "off".to_string()))
                .collect();
            self.tv.plan = Some(
                session::dry_session(&cfg, &id, &work, &changes, &[], true, false)
                    .map(|r| r.summary)
                    .map_err(|e| format!("{e:#}")),
            );
        }
        match self.tv.plan.clone() {
            Some(Ok(s)) => {
                status(ui, true, &self.t("tv_plan_ok"));
                body(
                    ui,
                    &self.tv_t(
                        "tv_sum_backup",
                        &[
                            ("n", s.settings_read.to_string()),
                            ("input", s.input.clone()),
                            ("mode", s.mode.clone()),
                        ],
                    ),
                );
                if s.set_by_person > 0 {
                    meta(
                        ui,
                        &self.tv_t("tv_sum_person", &[("n", s.set_by_person.to_string())]),
                    );
                }
                if s.card.is_empty() {
                    quiet(ui, &self.t("tv_sum_nothing"));
                } else {
                    section(ui, &self.t("tv_sum_card"));
                    for r in &s.card {
                        match &r.refused {
                            Some(why) => {
                                value_row(ui, &r.setting, &self.t("tv_sum_not_allowed"), why)
                            }
                            None => value_row(
                                ui,
                                &r.setting,
                                &format!("{} -> {}", r.before, r.after),
                                "",
                            ),
                        }
                    }
                    body(
                        ui,
                        &self.tv_t("tv_sum_applied", &[("n", s.applied.to_string())]),
                    );
                    if let Some(w) = &s.stopped {
                        callout(ui, &self.t("tv_sum_stopped"), w);
                    }
                    if s.put_back > 0 {
                        status(
                            ui,
                            true,
                            &self.tv_t("tv_sum_putback", &[("n", s.put_back.to_string())]),
                        );
                    }
                }
            }
            Some(Err(e)) => callout(ui, &self.t("tv_plan_failed"), &e),
            None => {}
        }
        if !b.guided.is_empty() {
            section(ui, &self.t("tv_guided_title"));
            for g in &b.guided {
                value_row(ui, &g.label, "", &self.t(&g.text));
            }
        }
        section(ui, &self.t("tv_cleanup_title"));
        body(ui, &self.t("tv_cleanup_body"));
        for c in session::cleanup_lines(&b, &Flags::all()) {
            let who = self.t(if c.machine {
                "tv_by_program"
            } else {
                "tv_by_you"
            });
            value_row(ui, &who, "", &self.t(&c.text));
            if let Some(k) = &c.check {
                meta(ui, &self.t(k));
            }
        }
    }

    // ---- 5. done ------------------------------------------------------------------------------------------------------

    pub(super) fn s_tv_done(&mut self, ui: &mut Ui) {
        self.tv_shot_demo();
        self.head(ui, "tv_done");
        if let Some(g) = &self.tv.guide {
            value_row(
                ui,
                &self.t("tv_done_tv"),
                &format!("{} {}", g.brand, g.model),
                "",
            );
        }
        if let Some(r) = self.tv.range {
            status(ui, r == Range::Agrees, &self.t(r.key()));
        }
        if let Some(c) = self.tv.chroma {
            status(ui, c, &self.t(if c { "tv_444_ok" } else { "tv_444_bad" }));
        }
        let steps = self.tv.menu_steps();
        let mut worst = 0usize;
        let mut n = 0usize;
        for s in steps.iter().filter(|s| **s > 0.0) {
            if let Some(a) = self.tv.advice(*s) {
                n += 1;
                if !a.colour_right {
                    worst += 1;
                }
            }
        }
        if n > 0 {
            status(
                ui,
                worst == 0,
                &self.tv_t(
                    "tv_done_steps",
                    &[("n", n.to_string()), ("off", worst.to_string())],
                ),
            );
        }
        if let Some(Ok(p)) = &self.tv.pack {
            meta(
                ui,
                &self.tv_t(
                    "tv_pack_done",
                    &[("n", p.stills.to_string()), ("size", self.tv.size.clone())],
                ),
            );
            meta(ui, &p.folder.display().to_string());
        }
        section(ui, &self.t("tv_done_close_title"));
        body(ui, &self.t("tv_done_close_body"));
        if let Some(cfg) = self.tv.cfg.clone()
            && let Some(id) = self.tv.guide.as_ref().and_then(|g| g.control.clone())
            && let Some(b) = cfg.brand.get(&id)
        {
            for c in session::cleanup_lines(b, &Flags::all())
                .into_iter()
                .filter(|c| !c.machine)
            {
                let mut t = self.tv.done.contains(&c.id);
                let desc = c.check.as_deref().map(|k| self.t(k)).unwrap_or_default();
                if tick_row(ui, &mut t, &self.t(&c.text), &desc).changed() {
                    if t {
                        self.tv.done.insert(c.id.clone());
                    } else {
                        self.tv.done.remove(&c.id);
                    }
                }
            }
        }
    }
}

fn toggle(set: &mut BTreeSet<&'static str>, k: &'static str) {
    if !set.remove(k) {
        set.insert(k);
    }
}
