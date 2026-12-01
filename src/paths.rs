//! Where things are on the stick: the program finds its folder from its own location.

use anyhow::{Result, bail};
use std::{
    env,
    path::{Path, PathBuf},
};

/// Folder name under `tools/` for this system.
pub fn platform_dir() -> &'static str {
    if cfg!(windows) {
        "win"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "mac-arm64"
    } else if cfg!(target_os = "macos") {
        "mac-x64"
    } else {
        "linux"
    }
}

/// The stick's root folder (the one holding `data/` and `tools/`).
/// `MONITOR_CALIBRATOR_ROOT` overrides it; a build run from `target/` uses the project folder;
/// inside `Monitor Calibrator.app/Contents/MacOS` it is the folder that holds the .app.
pub fn stick_root() -> PathBuf {
    if let Some(r) = env::var_os("MONITOR_CALIBRATOR_ROOT") {
        return PathBuf::from(r);
    }
    let exe = env::current_exe().unwrap_or_default();
    let mut dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    if let Some(app) = dir
        .ancestors()
        .find(|a| a.extension().is_some_and(|e| e == "app"))
    {
        return app.parent().map(Path::to_path_buf).unwrap_or(dir);
    }
    if let Some(project) = dir
        .ancestors()
        .find(|a| a.join("Cargo.toml").is_file() && a.join("data").is_dir())
    {
        return project.to_path_buf();
    }
    if dir.as_os_str().is_empty() {
        dir = PathBuf::from(".");
    }
    dir
}

pub fn data_dir() -> PathBuf {
    stick_root().join("data")
}

/// `Displays/`: one folder per screen (`<Name>/{Profiles,Backups,Reports,Work}`), the names people gave their
/// screens, and `Visits/` for the files of a start that belong to no one screen.
pub fn displays_dir() -> PathBuf {
    stick_root().join("Displays")
}

/// The Argyll `bin` folder: `MONITOR_CALIBRATOR_ARGYLL`, else `tools/<platform>/bin` on the stick.
pub fn argyll_bin() -> Option<PathBuf> {
    if let Some(p) = env::var_os("MONITOR_CALIBRATOR_ARGYLL") {
        return Some(PathBuf::from(p));
    }
    let bin = stick_root().join("tools").join(platform_dir()).join("bin");
    bin.is_dir().then_some(bin)
}

/// Full path of an Argyll tool. Only the stick's pinned `tools/<platform>/bin` (or the `MONITOR_CALIBRATOR_ARGYLL`
/// override) is used: an Argyll found on PATH would be an unpinned version.
pub fn argyll_tool(name: &str) -> Result<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    match argyll_bin() {
        Some(b) => Ok(b.join(file)),
        None => bail!(
            "tools/{} is missing from the stick (the colour tools are not there; copy the stick again)",
            platform_dir()
        ),
    }
}

/// True when macOS runs the .app from a randomised read-only copy (App Translocation) because it came in quarantined:
/// the `data/` and `tools/` folders beside the app on the stick are then out of reach.
pub fn translocated() -> bool {
    cfg!(target_os = "macos")
        && env::current_exe().is_ok_and(|p| p.to_string_lossy().contains("/AppTranslocation/"))
}

/// Plain steps for a translocated .app, built in because the stick's own text files cannot be found then.
pub const TRANSLOCATED_STEPS: &str = "macOS has moved the app to a temporary place, so it cannot see the files next to it on the stick. Quit, then do this once: open Terminal, type  xattr -dr com.apple.quarantine  and a space, drag \"Monitor Calibrator\" from the stick into the Terminal window, press Return, then open the app again from the stick. (The stick's OPEN-ON-MAC.txt has the same steps.)";
