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
                put(dest, &rel, &mut f, None)?;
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
