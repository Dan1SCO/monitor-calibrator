//! Working folders and the assessment files: `Displays/<Name>/Work/<YYYY-MM-DD HH.MM>/` holds one run's readings,
//! curves and `run.log`; the visit's `assessment.json` and report are written by the same helper.
//!
//! What was changed on a device, and how to put it back, is not here: that is the safe-change engine's log
//! (`changes.rs`).

use crate::report::Assessment;
use anyhow::{Context, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub struct RunDir {
    pub path: PathBuf,
}

/// Local date and time for reports.
pub fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Keep a name safe as a folder name (letters, digits, `-` and `_`; everything else becomes `_`).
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
    /// Create `<work>/<YYYY-MM-DD HH.MM>/`. Nothing existing is touched; a clash gets " 2", " 3".
    pub fn create(work: &Path) -> Result<RunDir> {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M").to_string();
        let mut path = work.join(&stamp);
        let mut n = 2;
        while path.exists() {
            path = work.join(format!("{stamp} {n}"));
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

pub fn load_assessment(path: &Path) -> Result<Assessment> {
    serde_json::from_str(&fs::read_to_string(path)?)
        .with_context(|| format!("cannot read {}", path.display()))
}
