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

/// Switch the loader on (plain error when Windows wants an administrator).
pub fn enable() -> Result<()> {
    set(true)
}

/// Holds the loader off for its lifetime and puts it back on drop.
pub struct LoaderGuard {
    /// Only true when this guard switched the loader off, so only then is it switched back on.
    was_on: bool,
    /// The loader was on and could not be paused (Windows needs an administrator for that).
    pub not_paused: bool,
}

impl LoaderGuard {
    /// Pause the loader if it is on. Windows only lets an administrator change it, so on failure the run carries on
    /// with the loader as it is and `not_paused` says so (the report notes it).
    pub fn pause() -> LoaderGuard {
        let on = state().unwrap_or(false);
        let paused = on && set(false).is_ok();
        LoaderGuard {
            was_on: paused,
            not_paused: on && !paused,
        }
    }
}

impl Drop for LoaderGuard {
    fn drop(&mut self) {
        if self.was_on
            && let Err(e) = set(true)
        {
            eprintln!("WARNING: the display calibration loader is still off: {e}");
        }
    }
}
