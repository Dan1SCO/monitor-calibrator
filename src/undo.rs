//! The marker for a session that has changed things: `results/in-progress.json` lists the run folders whose
//! `backup.json` has not been closed yet. If the program is killed mid-way, the next start finds the marker and offers
//! to put things back (the "recover" screen). A run that finished and installed its profile is marked complete: it
//! is offered again only when the Windows calibration loader it paused is still off.

use crate::{loader, paths, results};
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
    // A new change after an earlier completion makes the run open again.
    let _ = fs::remove_file(run_dir.join("complete.txt"));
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

/// The run measured and installed its profile successfully: quitting now must not be mistaken for a crash.
pub fn mark_complete(run_dir: &Path) -> Result<()> {
    fs::write(run_dir.join("complete.txt"), "installed and checked\n")?;
    Ok(())
}

pub fn is_complete(run_dir: &Path) -> bool {
    run_dir.join("complete.txt").is_file()
}

/// A completed run still has one job: the loader it paused must be switched back on.
pub fn loader_still_off(run_dir: &Path) -> bool {
    results::load_backup(&run_dir.join("backup.json")).is_ok_and(|b| b.loader_was_on == Some(true))
        && loader::state() == Some(false)
}

/// Runs that were never closed, newest last. Only those whose backup still exists; a completed run only while its
/// loader is still off (otherwise it is closed here).
pub fn pending() -> Vec<PathBuf> {
    read()
        .into_iter()
        .filter(|p| p.join("backup.json").is_file())
        .filter(|p| {
            if !is_complete(p) || loader_still_off(p) {
                return true;
            }
            let _ = mark_finished(p);
            false
        })
        .collect()
}
