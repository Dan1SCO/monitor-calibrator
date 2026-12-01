//! Where things are on the stick or on this computer: the program finds its folder from its own location.

use anyhow::{Result, bail};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// How the program is running right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// Running from a source checkout (`target/`).
    Dev,
    /// Running from this computer's per-user install folder.
    Installed,
    /// Running straight from a USB stick or another portable folder.
    Portable,
}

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

/// The current user's home directory, without extra crates.
pub fn user_home() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(PathBuf::from)
    }
}

/// Per-user install data folder for this OS (holds `data/`, `tools/`, `Displays/`, and on Windows/Linux the program).
pub fn install_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let base = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| user_home().map(|h| h.join("AppData").join("Local")))?;
        Some(base.join(crate::PRODUCT_NAME))
    }
    #[cfg(target_os = "macos")]
    {
        Some(
            user_home()?
                .join("Library")
                .join("Application Support")
                .join(crate::PRODUCT_NAME),
        )
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let base = env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home().map(|h| h.join(".local").join("share")))?;
        Some(base.join("monitor-calibrator"))
    }
}

/// Where the installed app lives (`Monitor Calibrator.app` on macOS, the executable on Windows and Linux).
pub fn installed_app_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(install_dir()?.join("monitor-calibrator.exe"))
    }
    #[cfg(target_os = "macos")]
    {
        Some(
            user_home()?
                .join("Applications")
                .join(format!("{}.app", crate::PRODUCT_NAME)),
        )
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Some(install_dir()?.join("monitor-calibrator"))
    }
}

/// The installed executable binary path.
pub fn installed_exe_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Some(
            installed_app_path()?
                .join("Contents")
                .join("MacOS")
                .join("monitor-calibrator"),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        installed_app_path()
    }
}

/// True when an installed copy is present on this computer.
pub fn is_installed() -> bool {
    installed_exe_path().is_some_and(|p| p.is_file())
}

fn same_or_inside(path: &Path, root: &Path) -> bool {
    let a = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let b = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    #[cfg(windows)]
    {
        let al = a.to_string_lossy().to_lowercase();
        let bl = b.to_string_lossy().to_lowercase();
        al == bl || al.starts_with(&format!("{bl}\\"))
    }
    #[cfg(not(windows))]
    {
        a == b || a.starts_with(&b)
    }
}

/// Whether this process is running from a dev checkout, an installed copy, or a portable stick/folder.
pub fn run_mode() -> RunMode {
    if let Some(m) = env::var_os("MONITOR_CALIBRATOR_MODE") {
        let s = m.to_string_lossy().to_lowercase();
        if s == "portable" {
            return RunMode::Portable;
        }
        if s == "installed" {
            return RunMode::Installed;
        }
    }
    let exe = env::current_exe().unwrap_or_default();
    if let Some(dir) = exe.parent()
        && dir
            .ancestors()
            .any(|a| a.join("Cargo.toml").is_file() && a.join("data").is_dir())
    {
        return RunMode::Dev;
    }
    if installed_app_path().is_some_and(|app| same_or_inside(&exe, &app))
        || install_dir().is_some_and(|d| same_or_inside(&exe, &d))
    {
        return RunMode::Installed;
    }
    RunMode::Portable
}

/// The `.app` bundle holding the running macOS executable, if any.
pub fn current_mac_app() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    exe.parent()?
        .ancestors()
        .find(|a| a.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

/// The root folder holding `data/`, `tools/` and `Displays/`.
/// `MONITOR_CALIBRATOR_ROOT` overrides it; a build run from `target/` uses the project folder;
/// an installed macOS `.app` in `~/Applications` uses `~/Library/Application Support/Monitor Calibrator`;
/// a portable `Monitor Calibrator.app` on a USB stick uses the folder holding the `.app`.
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
        if cfg!(target_os = "macos")
            && installed_app_path().is_some_and(|inst| same_or_inside(app, &inst))
            && let Some(support) = install_dir()
        {
            return support;
        }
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

/// Where the colour tools were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgyllOrigin {
    Override,
    Stick,
    /// Installed on this computer (found on PATH), used only when the stick has none.
    Path,
}

impl ArgyllOrigin {
    pub fn words(self) -> &'static str {
        match self {
            ArgyllOrigin::Override => "the folder named by MONITOR_CALIBRATOR_ARGYLL",
            ArgyllOrigin::Stick => "the stick's tools folder",
            ArgyllOrigin::Path => "ArgyllCMS installed on this computer (found on PATH)",
        }
    }
}

/// The Argyll `bin` folder and where it came from: `MONITOR_CALIBRATOR_ARGYLL`, else the stick's `tools/<platform>/bin`,
/// else an installed ArgyllCMS on PATH.
pub fn argyll_found() -> Option<(PathBuf, ArgyllOrigin)> {
    if let Some(p) = env::var_os("MONITOR_CALIBRATOR_ARGYLL") {
        return Some((PathBuf::from(p), ArgyllOrigin::Override));
    }
    let bin = stick_root().join("tools").join(platform_dir()).join("bin");
    if bin.is_dir() {
        return Some((bin, ArgyllOrigin::Stick));
    }
    let tool = if cfg!(windows) {
        "dispcal.exe"
    } else {
        "dispcal"
    };
    env::split_paths(&env::var_os("PATH")?)
        .find(|d| d.join(tool).is_file())
        .map(|d| (d, ArgyllOrigin::Path))
}

pub fn argyll_bin() -> Option<PathBuf> {
    argyll_found().map(|(p, _)| p)
}

/// Full path of an Argyll tool; a PATH install is the last choice because it is not the pinned version.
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
