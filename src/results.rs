//! Results folder writer: `results/<monitor-id>/<yyyy-mm-dd_hhmm>/` with backup, log, assessment and report.

use crate::{ddc::Saved, report::Assessment};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// What was there before, so everything can be put back.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Backup {
    pub created: String,
    pub monitor_id: String,
    /// The system's connection id for the monitor, kept apart from the id so two identical monitors can be told apart
    /// without tying the id to a port.
    #[serde(default)]
    pub instance: String,
    pub display_name: String,
    pub ddc: Vec<Saved>,
    pub refresh_hz: f64,
    pub loader_was_on: Option<bool>,
    /// The user's own profile for this display before the run (a full path), None when it used the system's or the
    /// factory one.
    pub previous_profile: Option<String>,
}

pub struct RunDir {
    pub path: PathBuf,
}

/// Local date and time for reports.
pub fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Keep a name safe as a folder name.
pub fn safe_name(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl RunDir {
    /// Create `<root>/<monitor-id>/<yyyy-mm-dd_hhmm>/`. Nothing existing is touched; a clash gets a suffix.
    pub fn create(root: &Path, monitor_id: &str) -> Result<RunDir> {
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M").to_string();
        let base = root.join(safe_name(monitor_id));
        let mut path = base.join(&stamp);
        let mut n = 2;
        while path.exists() {
            path = base.join(format!("{stamp}-{n}"));
            n += 1;
        }
        fs::create_dir_all(&path).with_context(|| format!("cannot create {}", path.display()))?;
        Ok(RunDir { path })
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    /// Add one line to `run.log`.
    pub fn log(&self, line: &str) -> Result<()> {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file("run.log"))?;
        writeln!(f, "{line}")?;
        Ok(())
    }

    pub fn save_backup(&self, b: &Backup) -> Result<()> {
        fs::write(self.file("backup.json"), serde_json::to_string_pretty(b)?)?;
        Ok(())
    }

    pub fn save_assessment(&self, a: &Assessment) -> Result<()> {
        fs::write(
            self.file("assessment.json"),
            serde_json::to_string_pretty(a)?,
        )?;
        Ok(())
    }

    pub fn write_report(&self, a: &Assessment) -> Result<PathBuf> {
        let p = self.file("report.html");
        fs::write(&p, crate::report::render(a))?;
        Ok(p)
    }
}

pub fn load_backup(path: &Path) -> Result<Backup> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

pub fn load_assessment(path: &Path) -> Result<Assessment> {
    serde_json::from_str(&fs::read_to_string(path)?)
        .with_context(|| format!("cannot read {}", path.display()))
}
