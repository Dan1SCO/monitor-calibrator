//! The before and after toggle: the screen is shown with straight-line curves (`dispwin -c`) and with its calibration
//! (`dispwin -L`, or the profile file when it could not be installed), over a picture drawn from `data/compare.toml`.
//! It is a temporary change of the screen's curves, so it is logged like the loader pause (a crash leaves a row that
//! start-up offers to put back), and the calibration is always loaded again when the preview ends, also on drop. Only the
//! curves are toggled: a monitor's own settings changed over DDC stay.

use crate::{
    argyll,
    changes::{ChangeLog, Class, Value},
    data::read_toml,
    loader::PauseLog,
    paths, setup_check,
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct Shape {
    /// `rect`, `ellipse` or `gradient`.
    pub kind: String,
    /// Tenths of a percent of the picture's width and height.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: Option<[u8; 3]>,
    pub top: Option<[u8; 3]>,
    pub bottom: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub hold_note_key: String,
    pub shape: Vec<Shape>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("compare.toml"))
}

pub struct Preview {
    argyll_no: u32,
    /// The profile file to load the calibration from when it is not installed; None loads the installed one.
    profile: Option<PathBuf>,
    /// The change-log row of the preview, marked put back at its end.
    logged: Option<(PathBuf, u64)>,
    /// Whether the screen showed its calibration when the preview began. The end puts the screen back to exactly
    /// that, not always to a loaded calibration.
    calibrated_at_start: bool,
    pub showing_before: bool,
    ended: bool,
}

fn run(args: Vec<String>) -> Result<()> {
    let r = argyll::run("dispwin", &args, 0, |_| {})?;
    if !r.ok() {
        bail!("the colour tools could not change the screen's curves");
    }
    Ok(())
}

impl Preview {
    /// Begin a preview. Nothing changes until [`Preview::show`] is called. Without a row in the screen's change log
    /// (no folders, or a log that cannot be saved) there is no preview: a crash would leave nothing to put back.
    pub fn start(
        argyll_no: u32,
        profile: Option<PathBuf>,
        log: Option<PauseLog>,
    ) -> Result<Preview> {
        let l =
            log.context("this screen has no change log, so the toggle could not be recorded")?;
        // What the screen shows now is what the end puts back (a screen that was not showing its calibration stays so).
        let calibrated_at_start = match setup_check::config() {
            Ok(cfg) => setup_check::read_curves(&cfg, argyll_no) != setup_check::Curves::NotLoaded,
            Err(_) => true,
        };
        let mut cl = ChangeLog::open(&l.log);
        cl.begin_session(&l.session)?;
        let id = cl
            .record_temporary(
                &l.session,
                &l.action,
                &l.device,
                Class::OsProfile,
                "curves_preview",
                "Screen curves (before and after preview)",
                Value::Switch(calibrated_at_start),
                Value::Switch(!calibrated_at_start),
            )
            .context("the toggle could not be recorded, so the screen was not changed")?;
        Ok(Preview {
            argyll_no,
            profile,
            logged: Some((l.log, id)),
            calibrated_at_start,
            showing_before: false,
            ended: false,
        })
    }

    fn after_args(&self) -> Vec<String> {
        match &self.profile {
            Some(p) => vec![format!("-d{}", self.argyll_no), p.display().to_string()],
            None => vec![format!("-d{}", self.argyll_no), "-L".into()],
        }
    }

    /// Show the screen before (straight-line curves) or after (its calibration), and read it back.
    pub fn show(&mut self, before: bool) -> Result<()> {
        if before {
            run(vec![format!("-d{}", self.argyll_no), "-c".into()])?;
        } else {
            run(self.after_args())?;
        }
        self.showing_before = before;
        if !before {
            let cfg = setup_check::config()?;
            if setup_check::read_curves(&cfg, self.argyll_no) == setup_check::Curves::NotLoaded {
                bail!("the calibration did not come back on the screen");
            }
        }
        Ok(())
    }

    /// Put the screen back as the preview found it and close the log row. Safe to call twice.
    pub fn end(&mut self) -> Result<()> {
        if self.ended {
            return Ok(());
        }
        if self.calibrated_at_start {
            run(self.after_args())?;
        } else {
            run(vec![format!("-d{}", self.argyll_no), "-c".into()])?;
        }
        self.ended = true;
        self.showing_before = false;
        if let Some((path, id)) = &self.logged
            && let Err(e) = ChangeLog::open(path).mark_reverted(*id)
        {
            return Err(
                e.context("the screen is back as it was, but the change log was not updated")
            );
        }
        Ok(())
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        if let Err(e) = self.end() {
            eprintln!("WARNING: the screen may still show its uncalibrated curves: {e:#}");
        }
    }
}
