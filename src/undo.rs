//! The marker for a session that has changed things: `results/in-progress.json` lists the run folders whose
//! `backup.json` has not been closed yet. If the program is killed mid-way, the next start finds the marker and offers
//! to put things back (the "recover" screen).

use crate::paths;
use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn marker() -> PathBuf {
    paths::results_dir().join("in-progress.json")
}

fn read() -> Vec<PathBuf> {
    fs::read_to_string(marker())
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<PathBuf>>(&t).ok())
        .unwrap_or_default()
}

fn write(list: &[PathBuf]) -> Result<()> {
    fs::create_dir_all(paths::results_dir())?;
    fs::write(marker(), serde_json::to_string_pretty(list)?)?;
    Ok(())
}

/// A run has saved a backup and may change the monitor.
pub fn mark_started(run_dir: &Path) -> Result<()> {
    let mut l = read();
    if !l.iter().any(|p| p == run_dir) {
        l.push(run_dir.to_path_buf());
    }
    write(&l)
}

/// The run is finished (done or put back).
pub fn mark_finished(run_dir: &Path) -> Result<()> {
    let l: Vec<PathBuf> = read().into_iter().filter(|p| p != run_dir).collect();
    write(&l)
}

/// Runs that were never closed, newest last. Only those whose backup still exists.
pub fn pending() -> Vec<PathBuf> {
    read()
        .into_iter()
        .filter(|p| p.join("backup.json").is_file())
        .collect()
}
