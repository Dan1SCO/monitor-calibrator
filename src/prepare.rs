//! `prepare-stick`: fetch the pinned ArgyllCMS builds, check their SHA-256, and unpack them onto the stick.
//! Downloads use the system `curl` (on Windows 11 and macOS), so the program carries no TLS stack.

use crate::data::{self, Package};
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::Command,
};

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = io::Read::read(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Download (when the cache has no matching file) and verify one package. Returns the archive path.
fn fetch(p: &Package, cache: &Path, log: &mut dyn FnMut(&str)) -> Result<PathBuf> {
    fetch_pinned(&p.url, &p.sha256, cache, log)
}

fn fetch_pinned(
    url: &str,
    sha256: &str,
    cache: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<PathBuf> {
    let p = &Package {
        platform: String::new(),
        url: url.to_string(),
        sha256: sha256.to_string(),
    };
    let name = p.url.rsplit('/').next().context("bad url")?;
    let file = cache.join(name);
    if file.is_file() && sha256_file(&file)? == p.sha256 {
        log(&format!("{name}: already downloaded, checksum matches"));
        return Ok(file);
    }
    log(&format!("{name}: downloading"));
    let part = cache.join(format!("{name}.part"));
    let st = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(&part)
        .arg(&p.url)
        .status()
        .context("cannot run curl")?;
    if !st.success() {
        bail!("download of {} failed (is the computer online?)", p.url);
    }
    let got = sha256_file(&part)?;
    if got != p.sha256 {
        bail!(
            "{name}: checksum {got} does not match the pinned {}; the download was kept as {}",
            p.sha256,
            part.display()
        );
    }
    fs::rename(&part, &file)?;
    log(&format!("{name}: checksum matches"));
    Ok(file)
}

/// Whether an archive entry (top folder already removed) belongs on the stick.
fn wanted(rel: &str) -> bool {
    rel.starts_with("bin/") || rel.starts_with("ref/") || rel == "License.txt"
}

fn put(dest: &Path, rel: &str, from: &mut dyn io::Read, mode: Option<u32>) -> Result<()> {
    let target = dest.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    io::copy(from, &mut File::create(&target)?)?;
    #[cfg(unix)]
    if let Some(m) = mode {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(m))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    Ok(())
}

fn extract(archive: &Path, dest: &Path) -> Result<usize> {
    let mut n = 0;
    let strip = |p: &Path| -> Option<String> {
        let mut c = p.components();
        c.next()?;
        let rel = c.as_path().to_string_lossy().replace('\\', "/");
        wanted(&rel).then_some(rel)
    };
    if archive.extension().is_some_and(|e| e == "zip") {
        let mut z = zip::ZipArchive::new(File::open(archive)?)?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(path) = f.enclosed_name() else {
                continue;
            };
            if f.is_dir() {
                continue;
            }
            if let Some(rel) = strip(&path) {
                let mode = f.unix_mode();
                put(dest, &rel, &mut f, mode)?;
                n += 1;
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(File::open(archive)?));
        for e in t.entries()? {
            let mut e = e?;
            if !e.header().entry_type().is_file() {
                continue;
            }
            let path = e.path()?.into_owned();
            let mode = e.header().mode().ok();
            if let Some(rel) = strip(&path) {
                put(dest, &rel, &mut e, mode)?;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Prepare the stick's `tools/` folder. `only` limits it to one platform folder name (`win`, `mac-arm64`, `mac-x64`).
pub fn prepare(
    stick: &Path,
    cache: &Path,
    only: Option<&str>,
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    prepare_argyll(stick, cache, only, log)?;
    prepare_ffmpeg(stick, cache, only, log)
}

/// Only the measuring tools (the pinned Argyll build, SHA-256 checked); the window's "Get the measuring tools" button.
pub fn prepare_argyll(
    stick: &Path,
    cache: &Path,
    only: Option<&str>,
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    let tools = data::tools()?;
    fs::create_dir_all(cache)?;
    for p in tools
        .argyll
        .package
        .iter()
        .filter(|p| only.is_none_or(|o| o == p.platform))
    {
        let archive = fetch(p, cache, log)?;
        let dest = stick.join("tools").join(&p.platform);
        let n = extract(&archive, &dest)?;
        log(&format!(
            "{}: {n} files unpacked into {}",
            p.platform,
            dest.display()
        ));
    }
    let notice = format!(
        "ArgyllCMS {} is included unchanged from {} (SHA-256 checked against the pin in data/tools.toml).\n\
         ArgyllCMS is free software under the GNU Affero General Public License version 3.\n\
         Licence text: the License.txt in each tools folder, and {}\n\
         Source code: {}\n",
        tools.argyll.version,
        tools.argyll.package.first().map_or("", |p| p.url.as_str()),
        tools.argyll.licence_url,
        tools.argyll.source_url
    );
    fs::write(stick.join("tools").join("ARGYLL-NOTICE.txt"), notice)?;
    Ok(())
}

/// Fetch the pinned ffmpeg builds (data/tools.toml `[ffmpeg]`) and put the listed files under `tools/<platform>/`.
/// A platform with no pinned build (the Mac) uses the ffmpeg already on the computer.
fn prepare_ffmpeg(
    stick: &Path,
    cache: &Path,
    only: Option<&str>,
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    let pins = data::tools()?.ffmpeg;
    for p in pins
        .package
        .iter()
        .filter(|p| only.is_none_or(|o| o == p.platform))
    {
        let archive = fetch_pinned(&p.url, &p.sha256, cache, log)?;
        let dest = stick.join("tools").join(&p.platform);
        let mut z = zip::ZipArchive::new(File::open(&archive)?)?;
        let mut n = 0;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(path) = f.enclosed_name() else {
                continue;
            };
            if f.is_dir() {
                continue;
            }
            let mut c = path.components();
            c.next();
            let rel = c.as_path().to_string_lossy().replace('\\', "/");
            if let Some(to) = p.files.get(&rel) {
                let mode = f.unix_mode().or(Some(0o755));
                put(&dest, to, &mut f, mode)?;
                n += 1;
            }
        }
        if n != p.files.len() {
            bail!(
                "{}: expected {} files from the ffmpeg archive, found {n}",
                p.platform,
                p.files.len()
            );
        }
        log(&format!(
            "ffmpeg {}: {n} files unpacked into {}",
            pins.version,
            dest.display()
        ));
    }
    let notice = format!(
        "ffmpeg {} (Windows: the \"essentials\" build by Gyan Doshi, {}) is included unchanged from {} (SHA-256 checked against the pin in data/tools.toml).\n\
         ffmpeg is free software; this build is under the GNU General Public License version 3 (FFMPEG-LICENSE.txt in the tools folder, and {}).\n\
         Source code: {}\n\
         On a Mac the program uses the ffmpeg already installed (Homebrew: brew install ffmpeg); none is bundled.\n",
        pins.version,
        pins.build_url,
        pins.package.first().map_or("", |p| p.url.as_str()),
        pins.licence_url,
        pins.source_url
    );
    fs::write(stick.join("tools").join("FFMPEG-NOTICE.txt"), notice)?;
    Ok(())
}

/// Copy a folder tree (keeps file modes on a Mac). Returns the number of files copied.
fn copy_tree(from: &Path, to: &Path) -> Result<usize> {
    copy_tree_except(from, to, &|_| false)
}

/// The same, leaving out the files `skip` says no to (the correction files of a kind the kit dropped).
fn copy_tree_except(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<usize> {
    let mut n = 0;
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from).with_context(|| format!("cannot read {}", from.display()))? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            n += copy_tree_except(&e.path(), &target, skip)?;
        } else if skip(&e.path()) {
            continue;
        } else {
            fs::copy(e.path(), &target)?;
            n += 1;
        }
    }
    Ok(n)
}

/// What goes on the stick besides the colour tools.
pub struct StickParts<'a> {
    /// The Windows program, copied to the stick's top folder.
    pub win_exe: Option<&'a Path>,
    /// A finished `Monitor Calibrator.app` (from `package-mac-app`), copied to the stick's top folder.
    pub mac_app: Option<&'a Path>,
    /// The Linux x86_64 program, copied to the stick's top folder with a double-click launcher.
    pub linux_bin: Option<&'a Path>,
}

/// Lay out the stick: `data/` (with the monitor library), the instructions, an empty `Displays/` folder and the
/// programs. `source` is the
/// folder that holds the project's `data/` and `stick/` (the project folder, or another stick).
pub fn lay_out(
    source: &Path,
    stick: &Path,
    parts: &StickParts,
    log: &mut dyn FnMut(&str),
) -> Result<()> {
    fs::create_dir_all(stick.join("Displays"))?;
    let same = fs::canonicalize(source).ok() == fs::canonicalize(stick).ok();
    if !same {
        // Correction files of a kind the kit dropped (`exclude_ccss_prefix` in the library rules) stay behind.
        let rules = source.join("data").join("library").join("rules.toml");
        let n = copy_tree_except(&source.join("data"), &stick.join("data"), &|p| {
            p.parent().is_some_and(|d| d.ends_with("library/ccss"))
                && p.file_name()
                    .is_some_and(|f| crate::library::ccss_excluded(&rules, &f.to_string_lossy()))
        })?;
        log(&format!("data: {n} files copied"));
        for name in ["README.txt", "OPEN-ON-MAC.txt"] {
            let from = source.join("stick").join(name);
            if from.is_file() {
                fs::copy(&from, stick.join(name))?;
                log(&format!("{name}: copied"));
            }
        }
    }
    // The signal check's grey steps (a picture, and a video when ffmpeg is there) for a console's media player.
    match crate::signal::config() {
        Ok(cfg) => match crate::signal::write_wedge(&cfg, &stick.join(&cfg.wedge.folder)) {
            Ok(f) => {
                log(&format!("{}: picture written", f.picture.display()));
                match (f.video, f.video_note) {
                    (Some(v), _) => log(&format!("{}: video written", v.display())),
                    (None, Some(n)) => log(&format!("grey steps video not made: {n}")),
                    _ => {}
                }
            }
            Err(e) => log(&format!("WARNING: the grey steps were not written: {e:#}")),
        },
        Err(e) => log(&format!("WARNING: signal.toml could not be read: {e:#}")),
    }
    if let Some(exe) = parts.win_exe {
        let name = "monitor-calibrator.exe";
        fs::copy(exe, stick.join(name))
            .with_context(|| format!("cannot copy {}", exe.display()))?;
        log(&format!("{name}: copied from {}", exe.display()));
    }
    if let Some(app) = parts.mac_app {
        let to = stick.join(app.file_name().context("the app has no name")?);
        let n = copy_tree(app, &to)?;
        log(&format!("{}: {n} files copied", to.display()));
    }
    if let Some(linux) = parts.linux_bin {
        let name = "monitor-calibrator";
        let to = stick.join(name);
        fs::copy(linux, &to).with_context(|| format!("cannot copy {}", linux.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&to, fs::Permissions::from_mode(0o755))?;
        }
        log(&format!("{name}: copied from {}", linux.display()));
        write_linux_stick_launchers(stick, log)?;
    }
    Ok(())
}

/// Write a double-clickable Linux desktop launcher and shell wrapper at the stick root.
fn write_linux_stick_launchers(stick: &Path, log: &mut dyn FnMut(&str)) -> Result<()> {
    let sh = stick.join("open-on-linux.sh");
    fs::write(
        &sh,
        "#!/usr/bin/env sh\nset -e\nDIR=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\nexec \"$DIR/monitor-calibrator\" \"$@\"\n",
    )?;
    let desktop = stick.join("Monitor Calibrator.desktop");
    fs::write(
        &desktop,
        "[Desktop Entry]\nType=Application\nName=Monitor Calibrator\nComment=Calibrate monitors and televisions with a colorimeter\nExec=sh -c 'exec \"$(dirname \"$1\")/monitor-calibrator\"' _ %k\nTerminal=false\nCategories=Graphics;Utility;\n",
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&sh, fs::Permissions::from_mode(0o755))?;
        fs::set_permissions(&desktop, fs::Permissions::from_mode(0o755))?;
    }
    log("Monitor Calibrator.desktop and open-on-linux.sh: written");
    Ok(())
}

/// Build `Monitor Calibrator.app` in `out` from one or two macOS programs. Two (arm64 and x86_64) are joined with
/// `lipo` into one universal program; run this on a Mac. The app is signed ad hoc (no developer account needed,
/// Apple Silicon refuses an unsigned program), so Gatekeeper's first-open steps in OPEN-ON-MAC.txt still apply.
pub fn package_mac_app(
    source: &Path,
    out: &Path,
    binaries: &[PathBuf],
    log: &mut dyn FnMut(&str),
) -> Result<PathBuf> {
    if binaries.is_empty() {
        bail!("give at least one macOS program (--bin)");
    }
    let app = out.join("Monitor Calibrator.app");
    let macos = app.join("Contents/MacOS");
    fs::create_dir_all(&macos)?;
    let exe = macos.join("monitor-calibrator");
    if let [one] = binaries {
        fs::copy(one, &exe)?;
    } else {
        let st = Command::new("lipo")
            .arg("-create")
            .args(binaries)
            .arg("-output")
            .arg(&exe)
            .status()
            .context(
                "cannot run lipo (it comes with the Xcode command line tools; run this on a Mac)",
            )?;
        if !st.success() {
            bail!("lipo failed");
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755))?;
    }
    let plist = fs::read_to_string(source.join("stick").join("Info.plist"))
        .context("stick/Info.plist is missing")?
        .replace("{version}", env!("CARGO_PKG_VERSION"));
    fs::write(app.join("Contents/Info.plist"), plist)?;
    log(&format!("{}: built", app.display()));
    match Command::new("codesign")
        .args(["--force", "--deep", "-s", "-"])
        .arg(&app)
        .status()
    {
        Ok(s) if s.success() => log("signed ad hoc (no developer account)"),
        _ => log("WARNING: could not sign the app ad hoc; on Apple Silicon it may not open"),
    }
    Ok(app)
}
