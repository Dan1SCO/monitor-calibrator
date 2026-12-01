//! The Windows display calibration loader. It reloads the installed curve and can overwrite the test curves
//! dispcal draws mid-run, so it is paused for a run and always switched back on (also on failure or panic).
//! On a Mac, ColorSync applies the profile's curve and there is nothing to pause.

use anyhow::Result;

/// Whether the loader is on. None where there is no such thing or it cannot be read. Read-only.
pub fn state() -> Option<bool> {
    #[cfg(windows)]
    {
        use windows::{Win32::UI::ColorSystem::WcsGetCalibrationManagementState, core::BOOL};
        let mut on = BOOL(0);
        // SAFETY: plain out-parameter.
        unsafe { WcsGetCalibrationManagementState(&mut on) }
            .as_bool()
            .then(|| on.as_bool())
    }
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
fn set(on: bool) -> Result<()> {
    use anyhow::bail;
    use windows::Win32::UI::ColorSystem::WcsSetCalibrationManagementState;
    // SAFETY: plain call; the system decides whether this user may change it.
    if unsafe { WcsSetCalibrationManagementState(on) }.as_bool() {
        Ok(())
    } else {
        bail!(
            "Windows would not change the display calibration loader; this step needs an administrator (use the shield button)"
        )
    }
}

#[cfg(not(windows))]
fn set(_: bool) -> Result<()> {
    Ok(())
}

/// Switch the loader on or off. Only the safe-change engine's loader writer and the guard below call this. Plain
/// error when Windows wants an administrator.
pub fn set_state(on: bool) -> Result<()> {
    set(on)
}

/// Switch the loader on, as the shield button's administrator step does (`enable-loader`): the loader is only ever
/// switched on from outside a run, and that is logged by the caller like any other change.
pub fn enable() -> Result<()> {
    set(true)
}

/// Where a paused loader is written down, so a run that dies while it is paused is offered the switch back.
pub struct PauseLog {
    pub log: std::path::PathBuf,
    pub session: String,
    pub action: String,
    pub device: crate::changes::Device,
}

/// Holds the loader off for its lifetime and puts it back on drop.
pub struct LoaderGuard {
    /// Only true when this guard switched the loader off, so only then is it switched back on.
    was_on: bool,
    /// The loader was on and could not be paused (Windows needs an administrator for that).
    pub not_paused: bool,
    /// The change log row for the pause, marked put back when the loader is switched on again.
    logged: Option<(std::path::PathBuf, u64)>,
    /// Why the loader was left alone, when it was not because Windows said no.
    pub why: Option<String>,
}

impl LoaderGuard {
    /// Pause the loader if it is on. Windows only lets an administrator change it, so on failure the run carries on
    /// with the loader as it is and `not_paused` says so (the report notes it). The pause is a temporary change in
    /// the screen's change log, so a crash leaves a row that start-up offers to put back.
    ///
    /// Nothing is changed unless the row that lets start-up find the pause again is written first: with no log (a
    /// screen without folders) or a log that cannot be saved, the loader is left as it is and `not_paused` says so.
    /// The change is checked against the loader's allow-list and read back; a pause that did not show is undone.
    pub fn pause(log: Option<PauseLog>) -> LoaderGuard {
        use crate::changes::{ChangeLog, Class, Rules, Value};
        let on = state().unwrap_or(false);
        let skip = |why: String| {
            eprintln!("the display calibration loader was left on: {why}");
            LoaderGuard {
                was_on: false,
                not_paused: true,
                logged: None,
                why: Some(why),
            }
        };
        if !on {
            return LoaderGuard {
                was_on: false,
                not_paused: false,
                logged: None,
                why: None,
            };
        }
        if let Err(e) = Rules::load().check(Class::OsLoader, "loader") {
            return skip(e.to_string());
        }
        let Some(l) = log else {
            return skip(
                "this screen has no change log, so the pause could not be recorded".into(),
            );
        };
        let mut cl = ChangeLog::open(&l.log);
        let recorded = cl.begin_session(&l.session).and_then(|()| {
            cl.record_temporary(
                &l.session,
                &l.action,
                &l.device,
                Class::OsLoader,
                "loader",
                "Windows calibration loader",
                Value::Switch(true),
                Value::Switch(false),
            )
        });
        let id = match recorded {
            Ok(id) => id,
            Err(e) => return skip(format!("the pause could not be recorded ({e:#})")),
        };
        let paused = match set(false) {
            Ok(()) if state() == Some(false) => true,
            Ok(()) => {
                // Windows said yes but still reports it on: put it back as it was and say so.
                let _ = set(true);
                false
            }
            Err(_) => false,
        };
        if !paused {
            // Nothing was changed: the row is not needed.
            let _ = cl.mark_reverted(id);
        }
        LoaderGuard {
            was_on: paused,
            not_paused: !paused,
            logged: paused.then_some((l.log, id)),
            why: None,
        }
    }
}

impl Drop for LoaderGuard {
    fn drop(&mut self) {
        if self.was_on {
            match set(true) {
                Ok(()) => {
                    if let Some((path, id)) = &self.logged {
                        let _ = crate::changes::ChangeLog::open(path).mark_reverted(*id);
                    }
                }
                Err(e) => eprintln!("WARNING: the display calibration loader is still off: {e}"),
            }
        }
    }
}
