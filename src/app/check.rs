//! "Check this screen" in Extras: the report's before half, read from the screen as found, changing nothing.

use super::{
    App, QuickFor,
    screens::report_summary,
    theme::{self, callout, choice_row, quiet, section},
};
use crate::{
    jobs::{Job, Request},
    report::{Assessment, DisplayResult},
    results::{self, RunDir},
};
use eframe::egui::Ui;
use std::path::PathBuf;

#[derive(Default)]
pub struct CheckState {
    pub open: bool,
    pub idx: usize,
    /// The HTML report of the last check.
    pub report: Option<PathBuf>,
}

impl App {
    pub(super) fn open_check(&mut self) {
        self.check.open = !self.check.open;
        if self.check.open && self.instruments.is_empty() {
            self.spawn(Request::Instruments);
        }
    }

    pub(super) fn check_panel(&mut self, ui: &mut Ui) {
        section(ui, &self.t("check_title"));
        quiet(ui, &self.t("check_body"));
        ui.add_space(4.0);
        if self.displays.is_empty() {
            quiet(ui, &self.t("check_no_screens"));
            return;
        }
        if self.displays.len() > 1 {
            for (i, d) in self.displays.iter().enumerate() {
                if choice_row(ui, self.check.idx == i, &d.friendly, "").clicked() {
                    self.check.idx = i;
                }
            }
        }
        let i = self.check.idx.min(self.displays.len() - 1);
        let measuring = self.busy == Some(Job::Quick) && matches!(self.quick_for, QuickFor::Screen);
        if measuring {
            let f = self.progress.as_ref().map_or(0.0, |p| p.fraction);
            theme::progress_bar(ui, "check_progress", f);
            quiet(ui, &self.t("check_measuring"));
        } else if self.instruments.is_empty() {
            callout(ui, &self.t("check_no_meter"), &self.t("check_no_meter_fix"));
            if theme::secondary_button(ui, &self.t("btn_look_for_meter"), !self.is_busy()).clicked()
            {
                self.spawn(Request::Instruments);
            }
        } else if theme::primary_button(ui, &self.t("btn_measure_screen"), !self.is_busy())
            .clicked()
        {
            self.quick_for = QuickFor::Screen;
            self.displays[i].error = None;
            let unit = self.unit(i);
            let pipe = self.pipe.clone();
            self.spawn(Request::Before(unit, pipe));
        }
        if let Some(e) = self.displays[i].error.clone() {
            callout(ui, &self.t("check_failed"), &e);
        }
        let (Some(cfg), Some(before)) = (crate::verdict::shared(), self.displays[i].before.clone())
        else {
            return;
        };
        ui.add_space(8.0);
        let aim = self.aim(i);
        let page = crate::verdict::build(
            cfg,
            &crate::verdict::Input {
                before: Some(&before),
                after: None,
                aim: &aim,
                changes: &[],
                profile: None,
                evenness: None,
                gamut: None,
            },
        );
        report_summary(ui, cfg, &page);
        if let Some(p) = self.check.report.clone()
            && theme::secondary_button(ui, &self.t("btn_open_report"), true).clicked()
        {
            let _ = crate::sys::open_path(&p);
        }
    }

    /// A check finished: keep the reading and write its report into this visit's folder.
    pub(super) fn on_check(&mut self, idx: usize, a: crate::analyse::Analysis) {
        let aim = self.aim(idx);
        let target = self.target_words(idx);
        let d = &mut self.displays[idx];
        d.before = Some(a.clone());
        let dir = RunDir {
            path: self
                .session_dir
                .join(format!("Check {}", results::safe_name(&d.friendly))),
        };
        let a = Assessment::now(vec![DisplayResult::as_found(
            &d.friendly,
            target,
            a,
            aim,
            None,
        )]);
        if std::fs::create_dir_all(&dir.path).is_ok() {
            let _ = dir.save_assessment(&a);
            self.check.report = dir.write_report(&a).ok();
        }
    }
}
