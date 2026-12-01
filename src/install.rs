//! Per-user installation and uninstallation for Windows, macOS, and Linux.
//! Never asks for an administrator password, UAC prompt, or sudo.

use crate::{
    data::read_toml,
    library, loader,
    paths::{self, RunMode},
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub app_name: String,
    pub unix_name: String,
    pub bundle_id: String,
    pub launch_agent_id: String,
    pub win_uninstall_key: String,
    pub win_run_value: String,
    pub desktop_comment: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            app_name: crate::PRODUCT_NAME.into(),
            unix_name: "monitor-calibrator".into(),
            bundle_id: "com.monitor-calibrator.app".into(),
            launch_agent_id: "com.monitor-calibrator.startup-check".into(),
            win_uninstall_key: "MonitorCalibrator".into(),
            win_run_value: "MonitorCalibratorCheck".into(),
            desktop_comment: "Calibrate monitors and televisions with a colorimeter".into(),
        }
    }
}

pub fn config() -> Config {
    read_toml::<Config>(&paths::data_dir().join("install.toml")).unwrap_or_default()
}

/// Choices for installing onto this computer.
#[derive(Debug, Clone)]
pub struct InstallOptions {
    /// Create a Start Menu shortcut (Windows), `~/Applications/Monitor Calibrator.app` (macOS),
    /// or XDG desktop entry + `~/.local/bin` symlink (Linux).
    pub create_launcher: bool,
    /// Copy existing `Displays/` data from the USB stick into the installed folder without overwriting newer files.
    pub copy_displays: bool,
    /// Run `startup-check --at-sign-in --apply` when this user signs in (per-user Run key / LaunchAgent / XDG autostart).
    pub startup_check: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            create_launcher: true,
            copy_displays: true,
            startup_check: false,
        }
    }
}

/// Current installation status on this computer (read-only).
#[derive(Debug, Clone)]
pub struct Status {
    pub mode: RunMode,
    pub installed: bool,
    pub install_dir: PathBuf,
    pub app_path: PathBuf,
    pub launcher_path: PathBuf,
    pub launcher_exists: bool,
    pub startup_check_enabled: bool,
    pub has_stick_displays: bool,
    pub win_loader_on: Option<bool>,
}

/// What `install` did.
#[derive(Debug, Clone)]
pub struct InstallReport {
    pub install_dir: PathBuf,
    pub app_path: PathBuf,
    pub launcher_path: Option<PathBuf>,
    pub startup_check: bool,
    pub files_copied: usize,
}

/// What `uninstall` removed.
#[derive(Debug, Clone)]
pub struct UninstallReport {
    pub removed: Vec<String>,
    pub kept_displays: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    version: String,
    installed_at: String,
    app_path: PathBuf,
    launcher_paths: Vec<PathBuf>,
    startup_check_path: Option<PathBuf>,
    win_uninstall_reg: bool,
    win_run_reg: bool,
}

fn manifest_path(dir: &Path) -> PathBuf {
    dir.join("installed.json")
}

/// Read-only status of this computer's installation.
pub fn status() -> Status {
    let cfg = config();
    let install_dir = paths::install_dir().unwrap_or_else(|| PathBuf::from("."));
    let app_path = paths::installed_app_path().unwrap_or_else(|| install_dir.clone());
    let launcher_path = launcher_location(&cfg, &app_path);
    let launcher_exists = launcher_path.exists();
    let startup_check_enabled = startup_entry_exists(&cfg);
    let stick_displays = paths::displays_dir();
    let has_stick_displays = stick_displays.is_dir()
        && fs::read_dir(&stick_displays)
            .ok()
            .is_some_and(|mut it| it.next().is_some());
    Status {
        mode: paths::run_mode(),
        installed: paths::is_installed(),
        install_dir,
        app_path,
        launcher_path,
        launcher_exists,
        startup_check_enabled,
        has_stick_displays,
        win_loader_on: loader::state(),
    }
}

fn launcher_location(cfg: &Config, app_path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let _ = app_path;
        let base = env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| paths::user_home().map(|h| h.join("AppData").join("Roaming")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(format!("{}.lnk", cfg.app_name))
    }
    #[cfg(target_os = "macos")]
    {
        let _ = cfg;
        app_path.to_path_buf()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = app_path;
        let base = env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| paths::user_home().map(|h| h.join(".local").join("share")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("applications")
            .join(format!("{}.desktop", cfg.unix_name))
    }
}

#[cfg(not(windows))]
fn startup_entry_path(cfg: &Config) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Some(
            paths::user_home()?
                .join("Library")
                .join("LaunchAgents")
                .join(format!("{}.plist", cfg.launch_agent_id)),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let base = env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| paths::user_home().map(|h| h.join(".config")))?;
        Some(
            base.join("autostart")
                .join(format!("{}-check.desktop", cfg.unix_name)),
        )
    }
}

fn startup_entry_exists(cfg: &Config) -> bool {
    #[cfg(windows)]
    {
        reg_query_value(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            &cfg.win_run_value,
        )
    }
    #[cfg(not(windows))]
    {
        startup_entry_path(cfg).is_some_and(|p| p.is_file())
    }
}

/// Install the program, its data, this computer's colour tools, and the chosen OS integration.
pub fn install(opts: &InstallOptions, log: &mut dyn FnMut(&str)) -> Result<InstallReport> {
    let cfg = config();
    let dest = paths::install_dir().context("cannot determine per-user install folder")?;
    let app_dest = paths::installed_app_path().context("cannot determine app install path")?;
    let exe_dest = paths::installed_exe_path().context("cannot determine executable path")?;
    let source = paths::stick_root();
    let cur_exe = env::current_exe().context("cannot locate running program")?;

    fs::create_dir_all(&dest)
        .with_context(|| format!("cannot create install folder {}", dest.display()))?;
    let mut copied = 0usize;

    // 1. Copy the program itself.
    copied += install_binary(&source, &cur_exe, &app_dest, &exe_dest, log)?;

    // 2. Copy data/ (skipping excluded CCSS files).
    let src_data = source.join("data");
    let dst_data = dest.join("data");
    if src_data.is_dir() && !same_dir(&src_data, &dst_data) {
        let rules = src_data.join("library").join("rules.toml");
        let n = copy_tree_filtered(&src_data, &dst_data, false, &|p| {
            p.parent().is_some_and(|d| d.ends_with("library/ccss"))
                && p.file_name()
                    .is_some_and(|f| library::ccss_excluded(&rules, &f.to_string_lossy()))
        })?;
        copied += n;
        log(&format!("Copied {n} data files"));
    }

    // 3. Copy only this computer's platform tools (e.g. tools/win, tools/mac-arm64, tools/linux).
    let plat = paths::platform_dir();
    let src_tools = source.join("tools").join(plat);
    let dst_tools = dest.join("tools").join(plat);
    if src_tools.is_dir() && !same_dir(&src_tools, &dst_tools) {
        let n = copy_tree_filtered(&src_tools, &dst_tools, false, &|_| false)?;
        copied += n;
        log(&format!("Copied {n} colour tool files ({plat})"));
    }
    for notice in ["ARGYLL-NOTICE.txt", "FFMPEG-NOTICE.txt"] {
        let f = source.join("tools").join(notice);
        if f.is_file() {
            let to = dest.join("tools").join(notice);
            if let Some(p) = to.parent() {
                fs::create_dir_all(p)?;
            }
            if !same_dir(&f, &to) {
                let _ = fs::copy(&f, &to);
            }
        }
    }

    // 4. Create Displays/ and optionally merge stick Displays/ without overwriting newer files.
    let dst_displays = dest.join("Displays");
    fs::create_dir_all(&dst_displays)?;
    let src_displays = paths::displays_dir();
    if opts.copy_displays && src_displays.is_dir() && !same_dir(&src_displays, &dst_displays) {
        let n = copy_tree_filtered(&src_displays, &dst_displays, true, &|_| false)?;
        if n > 0 {
            copied += n;
            log(&format!("Copied {n} saved display files"));
        }
    }

    // 5. OS launcher / shortcut + system registration (per-user, no admin).
    let mut launcher_paths = Vec::new();
    let mut launcher_path = None;
    let win_uninstall_reg = cfg!(windows) && opts.create_launcher;
    if opts.create_launcher {
        let lp = create_os_launcher(&cfg, &dest, &app_dest, &exe_dest, log)?;
        launcher_path = Some(lp.clone());
        launcher_paths.push(lp);
        #[cfg(target_os = "linux")]
        if let Some(bin_link) = create_linux_bin_symlink(&cfg, &exe_dest)? {
            launcher_paths.push(bin_link);
        }
        #[cfg(windows)]
        {
            register_windows_uninstall(&cfg, &dest, &exe_dest)?;
            log("Added per-user entry in Installed Apps");
        }
    }

    // 6. Optional sign-in startup check.
    let mut startup_check_path = None;
    let mut win_run_reg = false;
    if opts.startup_check {
        let (path, reg) = set_startup_check(&cfg, &exe_dest, true)?;
        startup_check_path = path;
        win_run_reg = reg;
        log("Enabled sign-in setup check");
    } else {
        let _ = set_startup_check(&cfg, &exe_dest, false);
    }

    // 7. Save manifest for clean uninstallation.
    let manifest = Manifest {
        version: env!("CARGO_PKG_VERSION").into(),
        installed_at: chrono::Local::now().to_rfc3339(),
        app_path: app_dest.clone(),
        launcher_paths,
        startup_check_path,
        win_uninstall_reg,
        win_run_reg,
    };
    fs::write(
        manifest_path(&dest),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    Ok(InstallReport {
        install_dir: dest,
        app_path: app_dest,
        launcher_path,
        startup_check: opts.startup_check,
        files_copied: copied,
    })
}

/// Remove the per-user installation cleanly. Keeps `Displays/` unless `remove_displays` is true.
pub fn uninstall(remove_displays: bool, log: &mut dyn FnMut(&str)) -> Result<UninstallReport> {
    let cfg = config();
    let dest = paths::install_dir().context("cannot determine per-user install folder")?;
    let app_dest = paths::installed_app_path().context("cannot determine app install path")?;
    let exe_dest = paths::installed_exe_path().context("cannot determine executable path")?;
    let mut removed = Vec::new();

    // Remove sign-in check entry.
    let _ = set_startup_check(&cfg, &exe_dest, false);
    removed.push("sign-in check entry".into());

    // Remove launcher(s).
    let lp = launcher_location(&cfg, &app_dest);
    if cfg!(not(target_os = "macos")) && lp.exists() {
        let _ = fs::remove_file(&lp);
        removed.push(lp.display().to_string());
    }
    #[cfg(target_os = "linux")]
    if let Some(h) = paths::user_home() {
        let link = h.join(".local").join("bin").join(&cfg.unix_name);
        if link.exists() || link.symlink_metadata().is_ok() {
            let _ = fs::remove_file(&link);
            removed.push(link.display().to_string());
        }
    }
    #[cfg(windows)]
    {
        let _ = reg_delete_key(&format!(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{}",
            cfg.win_uninstall_key
        ));
        removed.push("Windows Installed Apps entry".into());
    }

    // Remove app bundle or executable.
    #[cfg(target_os = "macos")]
    if app_dest.is_dir() {
        fs::remove_dir_all(&app_dest)?;
        removed.push(app_dest.display().to_string());
    }
    #[cfg(not(target_os = "macos"))]
    if exe_dest.is_file() {
        if fs::remove_file(&exe_dest).is_err() {
            // On Windows a running exe cannot be unlinked directly; rename it so it is out of the way.
            let old = exe_dest.with_extension("exe.old");
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&exe_dest, &old);
        }
        removed.push(exe_dest.display().to_string());
    }

    // Remove data/, tools/, installed.json.
    for sub in ["data", "tools"] {
        let p = dest.join(sub);
        if p.is_dir() {
            fs::remove_dir_all(&p)?;
            removed.push(p.display().to_string());
        }
    }
    let mp = manifest_path(&dest);
    if mp.is_file() {
        let _ = fs::remove_file(&mp);
    }
    let mut kept_displays = false;
    let disp = dest.join("Displays");
    if disp.is_dir() {
        if remove_displays {
            fs::remove_dir_all(&disp)?;
            removed.push(disp.display().to_string());
        } else {
            kept_displays = true;
        }
    }
    // Remove install_dir itself if empty.
    let _ = fs::remove_dir(&dest);
    log(&format!("Removed {} items", removed.len()));
    Ok(UninstallReport {
        removed,
        kept_displays,
    })
}

/// Launch the installed copy of the app (so the user can eject the USB stick).
pub fn launch_installed() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let app = paths::installed_app_path().context("installed app not found")?;
        if !app.is_dir() {
            bail!("{} is not installed", app.display());
        }
        Command::new("open")
            .arg("-n")
            .arg(&app)
            .spawn()
            .with_context(|| format!("cannot open {}", app.display()))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let exe = paths::installed_exe_path().context("installed program not found")?;
        if !exe.is_file() {
            bail!("{} is not installed", exe.display());
        }
        Command::new(&exe)
            .spawn()
            .with_context(|| format!("cannot start {}", exe.display()))?;
        Ok(())
    }
}

fn install_binary(
    source: &Path,
    cur_exe: &Path,
    app_dest: &Path,
    exe_dest: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<usize> {
    #[cfg(target_os = "macos")]
    {
        let _ = exe_dest;
        if let Some(parent) = app_dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if let Some(src_app) = paths::current_mac_app() {
            if !same_dir(&src_app, app_dest) {
                if app_dest.is_dir() {
                    fs::remove_dir_all(app_dest)?;
                }
                let n = copy_tree_filtered(&src_app, app_dest, false, &|_| false)?;
                let _ = Command::new("xattr")
                    .args(["-dr", "com.apple.quarantine"])
                    .arg(app_dest)
                    .status();
                log(&format!("Installed {} ({n} files)", app_dest.display()));
                return Ok(n);
            }
            return Ok(0);
        }
        let parent = app_dest.parent().context("missing ~/Applications")?;
        crate::prepare::package_mac_app(source, parent, &[cur_exe.to_path_buf()], log)?;
        Ok(2)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (source, app_dest);
        if same_dir(cur_exe, exe_dest) {
            return Ok(0);
        }
        if let Some(parent) = exe_dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(cur_exe, exe_dest)
            .with_context(|| format!("cannot copy program to {}", exe_dest.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(exe_dest, fs::Permissions::from_mode(0o755))?;
        }
        log(&format!("Installed {}", exe_dest.display()));
        Ok(1)
    }
}

fn create_os_launcher(
    cfg: &Config,
    dest: &Path,
    app_dest: &Path,
    exe_dest: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<PathBuf> {
    let lp = launcher_location(cfg, app_dest);
    #[cfg(windows)]
    {
        if let Some(parent) = lp.parent() {
            fs::create_dir_all(parent)?;
        }
        create_windows_shortcut(&lp, exe_dest, dest, &cfg.desktop_comment)?;
        log(&format!("Created Start Menu shortcut: {}", lp.display()));
        Ok(lp)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (dest, exe_dest);
        log(&format!("App ready in {}", lp.display()));
        Ok(lp)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = dest;
        if let Some(parent) = lp.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName={}\nComment={}\nExec=\"{}\"\nTerminal=false\nCategories=Graphics;Utility;\n",
            cfg.app_name,
            cfg.desktop_comment,
            exe_dest.display()
        );
        fs::write(&lp, content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&lp, fs::Permissions::from_mode(0o755))?;
        }
        log(&format!("Created application launcher: {}", lp.display()));
        Ok(lp)
    }
}

#[cfg(target_os = "linux")]
fn create_linux_bin_symlink(cfg: &Config, exe_dest: &Path) -> Result<Option<PathBuf>> {
    let Some(home) = paths::user_home() else {
        return Ok(None);
    };
    let bin_dir = home.join(".local").join("bin");
    fs::create_dir_all(&bin_dir)?;
    let link = bin_dir.join(&cfg.unix_name);
    if link.exists() || link.symlink_metadata().is_ok() {
        let _ = fs::remove_file(&link);
    }
    std::os::unix::fs::symlink(exe_dest, &link)?;
    Ok(Some(link))
}

fn set_startup_check(
    cfg: &Config,
    exe_dest: &Path,
    enable: bool,
) -> Result<(Option<PathBuf>, bool)> {
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enable {
            let cmd = format!(
                "\"{}\" startup-check --at-sign-in --apply",
                exe_dest.display()
            );
            reg_set_sz(key, &cfg.win_run_value, &cmd)?;
            Ok((None, true))
        } else {
            let _ = reg_delete_value(key, &cfg.win_run_value);
            Ok((None, false))
        }
    }
    #[cfg(target_os = "macos")]
    {
        let Some(plist_path) = startup_entry_path(cfg) else {
            return Ok((None, false));
        };
        if !enable {
            if plist_path.is_file() {
                let _ = fs::remove_file(&plist_path);
            }
            return Ok((None, false));
        }
        if let Some(p) = plist_path.parent() {
            fs::create_dir_all(p)?;
        }
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\"><dict>\n\
             <key>Label</key><string>{}</string>\n\
             <key>ProgramArguments</key><array>\n\
             <string>{}</string><string>startup-check</string><string>--at-sign-in</string><string>--apply</string>\n\
             </array>\n\
             <key>RunAtLoad</key><true/>\n\
             </dict></plist>\n",
            cfg.launch_agent_id,
            exe_dest.display()
        );
        fs::write(&plist_path, plist)?;
        Ok((Some(plist_path), false))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let Some(path) = startup_entry_path(cfg) else {
            return Ok((None, false));
        };
        if !enable {
            if path.is_file() {
                let _ = fs::remove_file(&path);
            }
            return Ok((None, false));
        }
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName={} Setup Check\nExec=\"{}\" startup-check --at-sign-in --apply\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            cfg.app_name,
            exe_dest.display()
        );
        fs::write(&path, content)?;
        Ok((Some(path), false))
    }
}

#[cfg(windows)]
fn create_windows_shortcut(lnk: &Path, target: &Path, work_dir: &Path, desc: &str) -> Result<()> {
    let esc = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.Description = '{}'; \
         $s.Save()",
        esc(&lnk.to_string_lossy()),
        esc(&target.to_string_lossy()),
        esc(&work_dir.to_string_lossy()),
        esc(desc),
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let st = cmd
        .status()
        .context("cannot run PowerShell to create shortcut")?;
    if !st.success() {
        bail!("creating Start Menu shortcut failed");
    }
    Ok(())
}

#[cfg(windows)]
fn register_windows_uninstall(cfg: &Config, dest: &Path, exe: &Path) -> Result<()> {
    let key = format!(
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{}",
        cfg.win_uninstall_key
    );
    reg_set_sz(&key, "DisplayName", &cfg.app_name)?;
    reg_set_sz(&key, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    reg_set_sz(&key, "InstallLocation", &dest.to_string_lossy())?;
    reg_set_sz(&key, "DisplayIcon", &exe.to_string_lossy())?;
    reg_set_sz(
        &key,
        "UninstallString",
        &format!("\"{}\" uninstall", exe.display()),
    )?;
    Ok(())
}

#[cfg(windows)]
fn reg_set_sz(key: &str, name: &str, val: &str) -> Result<()> {
    let mut cmd = Command::new("reg");
    cmd.args(["add", key, "/v", name, "/t", "REG_SZ", "/d", val, "/f"]);
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let st = cmd.status().context("cannot run reg.exe")?;
    if !st.success() {
        bail!("reg add failed for {key}\\{name}");
    }
    Ok(())
}

#[cfg(windows)]
fn reg_delete_value(key: &str, name: &str) -> Result<()> {
    let mut cmd = Command::new("reg");
    cmd.args(["delete", key, "/v", name, "/f"]);
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let _ = cmd.status();
    Ok(())
}

#[cfg(windows)]
fn reg_delete_key(key: &str) -> Result<()> {
    let mut cmd = Command::new("reg");
    cmd.args(["delete", key, "/f"]);
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let _ = cmd.status();
    Ok(())
}

#[cfg(windows)]
fn reg_query_value(key: &str, name: &str) -> bool {
    let mut cmd = Command::new("reg");
    cmd.args(["query", key, "/v", name]);
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd.output().is_ok_and(|o| o.status.success())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn copy_tree_filtered(
    from: &Path,
    to: &Path,
    keep_newer: bool,
    skip: &dyn Fn(&Path) -> bool,
) -> Result<usize> {
    let mut n = 0;
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from).with_context(|| format!("cannot read {}", from.display()))? {
        let e = e?;
        let src = e.path();
        let dst = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            n += copy_tree_filtered(&src, &dst, keep_newer, skip)?;
        } else if skip(&src) {
            continue;
        } else {
            if keep_newer && dst.is_file() {
                let sm = src.metadata().and_then(|m| m.modified()).ok();
                let dm = dst.metadata().and_then(|m| m.modified()).ok();
                if let (Some(s), Some(d)) = (sm, dm)
                    && d >= s
                {
                    continue;
                }
            }
            fs::copy(&src, &dst)?;
            n += 1;
        }
    }
    Ok(n)
}
