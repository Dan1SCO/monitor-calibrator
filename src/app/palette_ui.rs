//! Physical colour palette verification (ColorChecker Classic 24 patches) and viewing-light matching UI.

use super::{
    App,
    theme::{
        body, callout, hairline, meta, quiet, secondary_button, section, status, title, value_row,
    },
};
use crate::{
    ambient, argyll,
    palette::{self, LightAdvice, PaletteConfig, PaletteReport, Verdict},
    paths, sys,
    ti3::Ti3,
};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, Ui, pos2, vec2};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
};

enum Msg {
    Light(Result<LightAdvice, String>),
    Measured(Result<PaletteReport, String>),
}

#[derive(Default)]
pub struct PaletteState {
    pub cfg: Option<PaletteConfig>,
    pub report: Option<PaletteReport>,
    pub light: Option<LightAdvice>,
    pub card_open: bool,
    pub working: Option<&'static str>,
    pub error: Option<String>,
    rx: Option<Receiver<Msg>>,
}

impl PaletteState {
    pub fn busy(&self) -> bool {
        self.working.is_some()
    }
}

impl App {
    pub(super) fn palette_poll(&mut self) {
        let Some(rx) = &self.palette.rx else {
            return;
        };
        if let Ok(msg) = rx.try_recv() {
            self.palette.working = None;
            self.palette.rx = None;
            match msg {
                Msg::Light(Ok(l)) => {
                    self.palette.light = Some(l);
                    self.palette.error = None;
                }
                Msg::Light(Err(e)) => self.palette.error = Some(e),
                Msg::Measured(Ok(r)) => {
                    self.palette.report = Some(r);
                    self.palette.error = None;
                }
                Msg::Measured(Err(e)) => self.palette.error = Some(e),
            }
        }
    }

    pub(super) fn palette_ensure_cfg(&mut self) {
        if self.palette.cfg.is_none() {
            match palette::load() {
                Ok(c) => self.palette.cfg = Some(c),
                Err(e) => self.palette.error = Some(format!("{e:#}")),
            }
        }
    }

    pub(super) fn palette_shot_fill(&mut self) {
        self.palette_ensure_cfg();
        if let Some(cfg) = &self.palette.cfg {
            self.palette.report = Some(palette::synthetic_report(cfg));
            self.palette.light = Some(palette::viewing_light_advice(
                cfg,
                320.0,
                Some([0.3457, 0.3585]),
            ));
        }
    }

    pub(super) fn start_palette_light(&mut self) {
        if self.shot.is_some() || self.palette.busy() {
            return;
        }
        self.palette_ensure_cfg();
        let Some(cfg) = self.palette.cfg.clone() else {
            return;
        };
        let Some(amb_cfg) = ambient::config().ok() else {
            self.palette.error = Some("data/ambient.toml could not be read".into());
            return;
        };
        let inst = self.instruments.first().map_or(1, |x| x.0);
        let (tx, rx) = channel();
        self.palette.rx = Some(rx);
        self.palette.working = Some("light");
        self.palette.error = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = (|| -> anyhow::Result<LightAdvice> {
                if let Some(who) = sys::meter_in_use() {
                    anyhow::bail!("The colorimeter is in use by {who}. Close it and try again.");
                }
                let lux = ambient::read(inst, &amb_cfg, &cancel)?;
                Ok(palette::viewing_light_advice(&cfg, lux, None))
            })()
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Light(res));
            ctx.request_repaint();
        });
    }

    pub(super) fn start_palette_measure(&mut self) {
        if self.shot.is_some() || self.palette.busy() {
            return;
        }
        self.palette_ensure_cfg();
        let Some(cfg) = self.palette.cfg.clone() else {
            return;
        };
        let idx = self.pos.display.unwrap_or(0);
        let Some(d) = self.displays.get(idx) else {
            self.palette.error = Some("No screen is selected to measure.".into());
            return;
        };
        let argyll_no = d.argyll_no.unwrap_or(1);
        let inst = self.instruments.first().map_or(1, |x| x.0);
        let ccss = self.unit(idx).ccss;
        let work = self.session_dir.join("palette");
        let (tx, rx) = channel();
        self.palette.rx = Some(rx);
        self.palette.working = Some("measure");
        self.palette.error = None;
        let cancel = self.cancel.clone();
        cancel.store(false, Ordering::Relaxed);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = (|| -> anyhow::Result<PaletteReport> {
                if let Some(who) = sys::meter_in_use() {
                    anyhow::bail!("The colorimeter is in use by {who}. Close it and try again.");
                }
                fs::create_dir_all(&work)?;
                let src_ti1 = paths::data_dir().join("patches").join("colorchecker.ti1");
                let base = work.join("colorchecker");
                let dst_ti1 = base.with_extension("ti1");
                fs::copy(&src_ti1, &dst_ti1)?;
                let mut args = vec![
                    format!("-d{argyll_no}"),
                    format!("-c{inst}"),
                    "-y".into(),
                    "l".into(),
                ];
                if let Some(c) = ccss {
                    args.push("-X".into());
                    args.push(c.display().to_string());
                }
                args.push(base.display().to_string());
                argyll::run_with("dispread", &args, 180, Some(&cancel), |_| {})?;
                let ti3 = Ti3::read(&base.with_extension("ti3"))?;
                palette::evaluate_ti3(&cfg, &ti3)
            })()
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Measured(res));
            ctx.request_repaint();
        });
    }

    pub(super) fn s_palette(&mut self, ui: &mut Ui) {
        self.palette_ensure_cfg();
        title(ui, &self.t("palette_title"));
        status(ui, true, &self.t("palette_recommended_line"));
        ui.add_space(4.0);
        body(ui, &self.t("palette_body"));
        meta(ui, &self.t("palette_hardware_note"));
        ui.add_space(12.0);

        // 1. 24-patch ColorChecker Classic grid (signature visual at the top).
        section(ui, &self.t("palette_grid_heading"));
        let busy = self.palette.busy();
        if self.palette.working == Some("measure") {
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("palette_measuring"));
            });
            ui.add_space(6.0);
        }

        if let Some(cfg) = self.palette.cfg.clone() {
            paint_colorchecker_grid(ui, &cfg, self.palette.report.as_ref());
        }
        ui.add_space(8.0);
        if secondary_button(ui, &self.t("btn_palette_card"), !busy).clicked() {
            self.palette.card_open = true;
        }

        if let Some(rep) = &self.palette.report {
            ui.add_space(10.0);
            let ok = rep.verdict == Verdict::Pass;
            status(
                ui,
                ok,
                &self.tf(
                    "palette_verdict_line",
                    &[
                        ("verdict", rep.verdict.label().to_string()),
                        ("avg", format!("{:.2}", rep.avg_de)),
                        ("max", format!("{:.2}", rep.max_de)),
                    ],
                ),
            );
            value_row(
                ui,
                &self.t("palette_skin_label"),
                &format!("{:.2} ΔE00", rep.skin_avg_de),
                "",
            );
            value_row(
                ui,
                &self.t("palette_neutral_label"),
                &format!("{:.2} ΔE00", rep.neutral_avg_de),
                "",
            );
            if let Some((name, de)) = rep.worst.first() {
                value_row(
                    ui,
                    &self.t("palette_worst_label"),
                    &format!("{name} ({de:.2})"),
                    "",
                );
            }
        }

        ui.add_space(12.0);
        hairline(ui);
        ui.add_space(12.0);

        // 2. Viewing light on the physical palette.
        section(ui, &self.t("palette_light_heading"));
        meta(ui, &self.t("palette_light_hint"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if secondary_button(ui, &self.t("btn_read_palette_light"), !busy).clicked() {
                self.start_palette_light();
            }
            if self.palette.working == Some("light") {
                ui.spinner();
                quiet(ui, &self.t("palette_reading_light"));
            }
        });
        if let Some(l) = &self.palette.light {
            ui.add_space(6.0);
            value_row(
                ui,
                &self.t("palette_lux_label"),
                &format!("{:.0} lux", l.lux),
                "",
            );
            value_row(
                ui,
                &self.t("palette_nits_label"),
                &format!("{:.0} cd/m2", l.recommended_nits),
                "",
            );
            value_row(ui, &self.t("palette_std_label"), l.illuminant, "");
            if let Some(w) = &l.warning {
                ui.add_space(4.0);
                callout(ui, &self.t("palette_light_warn"), w);
            }
        }

        if let Some(e) = &self.palette.error {
            ui.add_space(8.0);
            callout(ui, &self.t("palette_failed"), e);
        }
    }

    /// Full-window neutral-grey ColorChecker Classic comparison card (click or Esc to close).
    pub(super) fn palette_card_overlay(&mut self, ui: &mut Ui) -> bool {
        if !self.palette.card_open {
            return false;
        }
        let mut close = false;
        ui.ctx().input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                close = true;
            }
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(119, 119, 119)))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                if ui
                    .interact(
                        rect,
                        ui.scope_id().with("palette_card_bg"),
                        egui::Sense::click(),
                    )
                    .clicked()
                {
                    close = true;
                }
                if let Some(cfg) = &self.palette.cfg {
                    let pad = 32.0;
                    let inner = rect.shrink(pad);
                    let cols = 6usize;
                    let rows = 4usize;
                    let gap = 10.0;
                    let cell_w = ((inner.width() - gap * (cols as f32 - 1.0)) / cols as f32)
                        .min((inner.height() - 40.0 - gap * (rows as f32 - 1.0)) / rows as f32);
                    let total_w = cell_w * cols as f32 + gap * (cols as f32 - 1.0);
                    let total_h = cell_w * rows as f32 + gap * (rows as f32 - 1.0);
                    let start = pos2(
                        inner.center().x - total_w * 0.5,
                        inner.center().y - total_h * 0.5,
                    );
                    let painter = ui.painter();
                    for (i, p) in cfg.patch.iter().enumerate() {
                        let c = i % cols;
                        let r = i / cols;
                        let x = start.x + c as f32 * (cell_w + gap);
                        let y = start.y + r as f32 * (cell_w + gap);
                        let tile = Rect::from_min_size(pos2(x, y), vec2(cell_w, cell_w));
                        painter.rect_filled(
                            tile,
                            4.0,
                            Color32::from_rgb(p.srgb[0], p.srgb[1], p.srgb[2]),
                        );
                    }
                    painter.text(
                        pos2(inner.center().x, start.y + total_h + 20.0),
                        Align2::CENTER_CENTER,
                        "Hold your physical ColorChecker next to the screen · Click or press Esc to close",
                        FontId::proportional(13.0),
                        Color32::from_rgb(235, 235, 235),
                    );
                }
            });
        if close {
            self.palette.card_open = false;
        }
        true
    }
}

fn paint_colorchecker_grid(ui: &mut Ui, cfg: &PaletteConfig, report: Option<&PaletteReport>) {
    let cols = 6usize;
    let rows = cfg.patch.len().div_ceil(cols);
    let gap = 6.0;
    let avail = ui.available_width();
    let tile_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(40.0, 96.0);
    let tile_h = (tile_w * 0.78).clamp(36.0, 72.0);
    let total_w = tile_w * cols as f32 + gap * (cols as f32 - 1.0);
    let total_h = tile_h * rows as f32 + gap * (rows as f32 - 1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(total_w, total_h), egui::Sense::hover());
    let painter = ui.painter();
    let border = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28));

    for (i, p) in cfg.patch.iter().enumerate() {
        let c = i % cols;
        let r = i / cols;
        let x = rect.min.x + c as f32 * (tile_w + gap);
        let y = rect.min.y + r as f32 * (tile_h + gap);
        let tile = Rect::from_min_size(pos2(x, y), vec2(tile_w, tile_h));
        let fill = Color32::from_rgb(p.srgb[0], p.srgb[1], p.srgb[2]);
        painter.rect_filled(tile, 4.0, fill);
        painter.rect_stroke(tile, 4.0, border, egui::StrokeKind::Inside);

        let luma = 0.2126 * f32::from(p.srgb[0])
            + 0.7152 * f32::from(p.srgb[1])
            + 0.0722 * f32::from(p.srgb[2]);
        let fg = if luma > 135.0 {
            Color32::from_rgb(20, 20, 22)
        } else {
            Color32::from_rgb(245, 245, 247)
        };
        if let Some(res) = report.and_then(|rep| rep.patches.iter().find(|x| x.id == p.id)) {
            painter.text(
                tile.center(),
                Align2::CENTER_CENTER,
                format!("{:.1}", res.de2000),
                FontId::proportional(12.0),
                fg,
            );
        }
    }
}
