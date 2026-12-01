//! Where things are on the stick: the program finds its folder from its own location.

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

pub fn results_dir() -> PathBuf {
    stick_root().join("results")
}

/// The Argyll `bin` folder: `MONITOR_CALIBRATOR_ARGYLL`, else `tools/<platform>/bin` on the stick.
pub fn argyll_bin() -> Option<PathBuf> {
    if let Some(p) = env::var_os("MONITOR_CALIBRATOR_ARGYLL") {
        return Some(PathBuf::from(p));
    }
    let bin = stick_root().join("tools").join(platform_dir()).join("bin");
    bin.is_dir().then_some(bin)
}

/// Full path of an Argyll tool, or its bare name (looked up on PATH) when the stick has none.
pub fn argyll_tool(name: &str) -> PathBuf {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    match argyll_bin() {
        Some(b) => b.join(file),
        None => PathBuf::from(file),
    }
}
