//! Startup portable-vs-install choice and the per-user Install / Uninstall screen.

use super::{
    App,
    theme::{
        body, callout, choice_row, disclosure, hairline, meta, quiet, secondary_button, section,
        status, tick_row, title,
    },
};
use crate::{
    install::{self, InstallOptions, InstallReport, Status, UninstallReport},
    paths::RunMode,
};
use eframe::egui::Ui;
use std::sync::mpsc::{Receiver, channel};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StartPick {
    #[default]
    Portable,
    Install,
}

enum Msg {
    Installed(Result<InstallReport, String>),
    Uninstalled(Result<UninstallReport, String>),
}

pub struct InstallState {
    pub pick: StartPick,
    pub status: Status,
    pub opts: InstallOptions,
    pub remove_displays: bool,
    pub uninstall_open: bool,
    pub working: Option<&'static str>,
    pub done_install: Option<InstallReport>,
    pub done_uninstall: Option<UninstallReport>,
    pub error: Option<String>,
    rx: Option<Receiver<Msg>>,
}

impl Default for InstallState {
    fn default() -> Self {
        let st = install::status();
        let opts = InstallOptions {
            create_launcher: true,
            copy_displays: st.has_stick_displays,
            startup_check: st.startup_check_enabled,
        };
        Self {
            pick: StartPick::Portable,
            status: st,
            opts,
            remove_displays: false,
            uninstall_open: false,
            working: None,
            done_install: None,
            done_uninstall: None,
            error: None,
            rx: None,
        }
    }
}

impl InstallState {
    pub fn busy(&self) -> bool {
        self.working.is_some()
    }

    pub fn refresh(&mut self) {
        self.status = install::status();
        self.opts.startup_check = self.status.startup_check_enabled;
    }
}

impl App {
    pub(super) fn install_poll(&mut self) {
        let Some(rx) = &self.install.rx else {
            return;
        };
        if let Ok(msg) = rx.try_recv() {
            self.install.working = None;
            self.install.rx = None;
            match msg {
                Msg::Installed(Ok(rep)) => {
                    self.install.done_install = Some(rep);
                    self.install.done_uninstall = None;
                    self.install.error = None;
                    self.install.refresh();
                }
                Msg::Installed(Err(e)) => {
                    self.install.error = Some(e);
                }
                Msg::Uninstalled(Ok(rep)) => {
                    self.install.done_uninstall = Some(rep);
                    self.install.done_install = None;
                    self.install.error = None;
                    self.install.refresh();
                }
                Msg::Uninstalled(Err(e)) => {
                    self.install.error = Some(e);
                }
            }
        }
    }

    pub(super) fn start_install(&mut self) {
        if self.shot.is_some() || self.install.busy() {
            return;
        }
        let opts = self.install.opts.clone();
        let (tx, rx) = channel();
        self.install.rx = Some(rx);
        self.install.working = Some("install");
        self.install.error = None;
        self.install.done_install = None;
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = install::install(&opts, &mut |_| {}).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Installed(res));
            ctx.request_repaint();
        });
    }

    pub(super) fn start_uninstall(&mut self) {
        if self.shot.is_some() || self.install.busy() {
            return;
        }
        let remove_displays = self.install.remove_displays;
        let (tx, rx) = channel();
        self.install.rx = Some(rx);
        self.install.working = Some("uninstall");
        self.install.error = None;
        self.install.done_uninstall = None;
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res =
                install::uninstall(remove_displays, &mut |_| {}).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Uninstalled(res));
            ctx.request_repaint();
        });
    }

    pub(super) fn open_installed_and_quit(&mut self) {
        if self.shot.is_some() {
            return;
        }
        match install::launch_installed() {
            Ok(()) => self
                .ctx
                .send_viewport_cmd(eframe::egui::ViewportCommand::Close),
            Err(e) => self.install.error = Some(format!("{e:#}")),
        }
    }

    /// Startup screen when launched from a USB stick / portable folder.
    pub(super) fn s_mode_choice(&mut self, ui: &mut Ui) {
        if crate::paths::translocated() {
            title(ui, "Open it straight from the stick");
            body(ui, crate::paths::TRANSLOCATED_STEPS);
            return;
        }
        title(ui, &self.t("mode_choice_title"));
        body(ui, &self.t("mode_choice_body"));
        ui.add_space(12.0);
        if self.install.status.installed {
            status(ui, true, &self.t("mode_choice_already_installed"));
            ui.add_space(8.0);
        }
        if choice_row(
            ui,
            self.install.pick == StartPick::Portable,
            &self.t("mode_portable_title"),
            &self.t("mode_portable_desc"),
        )
        .clicked()
        {
            self.install.pick = StartPick::Portable;
        }
        let install_title = if self.install.status.installed {
            self.t("mode_update_title")
        } else {
            self.t("mode_install_title")
        };
        if choice_row(
            ui,
            self.install.pick == StartPick::Install,
            &install_title,
            &self.t("mode_install_desc"),
        )
        .clicked()
        {
            self.install.pick = StartPick::Install;
        }
        if let Some(e) = &self.install.error {
            ui.add_space(8.0);
            callout(ui, &self.t("install_failed"), e);
        }
    }

    /// Per-user installer / system setup / uninstall screen.
    pub(super) fn s_install(&mut self, ui: &mut Ui) {
        let st = self.install.status.clone();
        let heading = if st.installed {
            self.t("install_manage_title")
        } else {
            self.t("install_title")
        };
        title(ui, &heading);
        body(ui, &self.t("install_body"));
        ui.add_space(12.0);

        section(ui, &self.t("install_where_heading"));
        meta(ui, &self.t("install_app_label"));
        body(ui, &st.app_path.display().to_string());
        if st.install_dir != st.app_path.parent().unwrap_or(&st.app_path) {
            ui.add_space(6.0);
            meta(ui, &self.t("install_data_label"));
            body(ui, &st.install_dir.display().to_string());
        }
        ui.add_space(6.0);
        hairline(ui);
        ui.add_space(12.0);

        section(ui, &self.t("install_config_heading"));
        let launcher_title = self.t("install_launcher_title");
        let launcher_desc = if cfg!(windows) {
            self.t("install_launcher_win")
        } else if cfg!(target_os = "macos") {
            self.t("install_launcher_mac")
        } else {
            self.t("install_launcher_linux")
        };
        tick_row(
            ui,
            &mut self.install.opts.create_launcher,
            &launcher_title,
            &launcher_desc,
        );
        if st.mode != RunMode::Installed && st.has_stick_displays {
            let copy_title = self.t("install_copy_displays_title");
            let copy_desc = self.t("install_copy_displays_desc");
            tick_row(
                ui,
                &mut self.install.opts.copy_displays,
                &copy_title,
                &copy_desc,
            );
        }
        let startup_title = self.t("install_startup_title");
        let startup_desc = self.t("install_startup_desc");
        tick_row(
            ui,
            &mut self.install.opts.startup_check,
            &startup_title,
            &startup_desc,
        );

        if st.win_loader_on == Some(false) {
            ui.add_space(8.0);
            callout(
                ui,
                &self.t("install_win_loader_off"),
                &self.t("install_win_loader_hint"),
            );
            if secondary_button(ui, &self.t("btn_ask_windows"), !self.is_busy()).clicked() {
                self.spawn(crate::jobs::Request::EnableLoader);
            }
        }

        let busy = self.install.busy();
        if busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spinner();
                quiet(ui, &self.t("install_working"));
            });
        }

        if let Some(rep) = &self.install.done_install {
            ui.add_space(10.0);
            status(
                ui,
                true,
                &self.tf(
                    "install_done_line",
                    &[("path", rep.app_path.display().to_string())],
                ),
            );
            if st.mode != RunMode::Installed {
                meta(ui, &self.t("install_eject_hint"));
                ui.add_space(6.0);
                if secondary_button(ui, &self.t("btn_open_installed"), !busy).clicked() {
                    self.open_installed_and_quit();
                }
            }
        }
        if let Some(rep) = &self.install.done_uninstall {
            ui.add_space(10.0);
            let msg = if rep.kept_displays {
                self.t("uninstall_done_kept")
            } else {
                self.t("uninstall_done_all")
            };
            status(ui, true, &msg);
        }
        if let Some(e) = &self.install.error {
            ui.add_space(8.0);
            callout(ui, &self.t("install_failed"), e);
        }

        if st.installed {
            ui.add_space(16.0);
            if disclosure(
                ui,
                self.install.uninstall_open,
                &self.t("uninstall_heading"),
            )
            .clicked()
            {
                self.install.uninstall_open = !self.install.uninstall_open;
            }
            if self.install.uninstall_open {
                ui.add_space(6.0);
                let rm_title = self.t("uninstall_remove_data_title");
                let rm_desc = self.t("uninstall_remove_data_desc");
                tick_row(ui, &mut self.install.remove_displays, &rm_title, &rm_desc);
                ui.add_space(6.0);
                if secondary_button(ui, &self.t("btn_uninstall"), !busy).clicked() {
                    self.start_uninstall();
                }
            }
        }
    }
}
