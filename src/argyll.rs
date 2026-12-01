//! ArgyllCMS as child processes: a runner and one wrapper per tool, with the argument sets of the seed scripts.

use crate::{display::Display, paths};
use anyhow::{Context, Result, bail};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

pub struct RunResult {
    pub code: Option<i32>,
    /// Every output line (standard output and error together).
    pub lines: Vec<String>,
}

impl RunResult {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

/// Run an Argyll tool. `ARGYLL_NOT_INTERACTIVE=1` is set and `enters` newlines are written to its input, as the seed
/// scripts do (without them a tool waits for a key press). Each output line goes to `on_line` as it arrives.
pub fn run(
    tool: &str,
    args: &[String],
    enters: usize,
    mut on_line: impl FnMut(&str),
) -> Result<RunResult> {
    let exe = paths::argyll_tool(tool);
    let mut cmd = Command::new(&exe);
    cmd.args(args)
        .env("ARGYLL_NOT_INTERACTIVE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // no console window
    let mut child = cmd.spawn().with_context(|| {
        format!(
            "cannot start {} (is the tools folder on the stick?)",
            exe.display()
        )
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        // A tool that exits early closes the pipe; that is not an error here.
        let _ = stdin.write_all("\n".repeat(enters).as_bytes());
    }
    let (tx, rx) = mpsc::channel::<String>();
    let mut readers = Vec::new();
    for stream in [
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let tx = tx.clone();
        readers.push(thread::spawn(move || {
            let mut stream = stream;
            let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
            while let Ok(n) = stream.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                for &b in &chunk[..n] {
                    // Argyll ends progress lines with \r as well as \n.
                    if b == b'\n' || b == b'\r' {
                        if !buf.is_empty() {
                            let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
                            buf.clear();
                        }
                    } else {
                        buf.push(b);
                    }
                }
            }
            if !buf.is_empty() {
                let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
            }
        }));
    }
    drop(tx);
    let mut lines = Vec::new();
    for l in rx {
        on_line(&l);
        lines.push(l);
    }
    for r in readers {
        let _ = r.join();
    }
    let status = child.wait()?;
    Ok(RunResult {
        code: status.code(),
        lines,
    })
}

// ---- display and instrument lists -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ArgyllDisplay {
    /// The number to pass with `-d`.
    pub no: u32,
    pub description: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

fn usage_items(lines: &[String], flag: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut inside = false;
    for l in lines {
        let t = l.trim_start();
        if t.starts_with(flag) {
            inside = true;
            continue;
        }
        if inside {
            if t.starts_with('-') {
                break;
            }
            if let Some((n, rest)) = t.split_once(" = '")
                && let (Ok(n), Some(text)) = (n.trim().parse::<u32>(), rest.rsplit_once('\''))
            {
                out.push((n, text.0.to_string()));
            }
        }
    }
    out
}

/// Parse `'DISPLAY1, at 2560, 0, width 2560, height 1440 (Primary Display)'`.
fn parse_geometry(desc: &str) -> Option<(i32, i32, u32, u32)> {
    let after = desc.split(", at ").nth(1)?;
    let mut nums = after
        .split(|c: char| !(c.is_ascii_digit() || c == '-'))
        .filter(|s| !s.is_empty() && *s != "-")
        .map(str::parse::<i64>);
    let x = nums.next()?.ok()?;
    let y = nums.next()?.ok()?;
    let w = nums.next()?.ok()?;
    let h = nums.next()?.ok()?;
    Some((x as i32, y as i32, w as u32, h as u32))
}

/// The displays Argyll can measure, from the tool's usage text (opens no window, measures nothing).
pub fn list_displays() -> Result<Vec<ArgyllDisplay>> {
    let r = run("dispcal", &["-?".to_string()], 0, |_| {})?;
    let items = usage_items(&r.lines, "-d n");
    if items.is_empty() {
        bail!("dispcal listed no displays");
    }
    Ok(items
        .into_iter()
        .map(|(no, description)| {
            let (x, y, width, height) = parse_geometry(&description).unwrap_or_default();
            ArgyllDisplay {
                no,
                description,
                x,
                y,
                width,
                height,
            }
        })
        .collect())
}

/// The colorimeters Argyll sees, as (number, text).
pub fn list_instruments() -> Result<Vec<(u32, String)>> {
    let r = run("dispcal", &["-?".to_string()], 0, |_| {})?;
    Ok(usage_items(&r.lines, "-c listno"))
}

/// Argyll's display number for one of our displays: same top-left corner, else the primary on a single display.
pub fn match_display(list: &[ArgyllDisplay], d: &Display) -> Option<u32> {
    // Same top-left corner. A Mac reports sizes in points where we have pixels, so the width only breaks ties.
    let at: Vec<&ArgyllDisplay> = list.iter().filter(|a| a.x == d.x && a.y == d.y).collect();
    at.iter()
        .find(|a| a.width == d.width)
        .or(at.first())
        .map(|a| a.no)
}

// ---- argument sets --------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Curve {
    /// A plain power curve: `-g`.
    Power(f64),
    /// BT.1886 on the display's real black: `-G g -f 0`.
    Bt1886(f64),
    /// The sRGB curve: `-g s`.
    Srgb,
}

#[derive(Debug, Clone)]
pub struct DispcalSpec {
    pub display: u32,
    pub instrument: u32,
    pub ccss: Option<PathBuf>,
    pub white_xy: [f64; 2],
    pub curve: Curve,
    pub nits: Option<f64>,
    /// v, l, m or h.
    pub quality: char,
    /// Output base name (the .cal is written beside it).
    pub out_base: PathBuf,
    /// Also write a matrix/shaper profile here.
    pub profile: Option<PathBuf>,
}

fn s(v: impl ToString) -> String {
    v.to_string()
}

fn ccss_args(ccss: &Option<PathBuf>) -> Vec<String> {
    ccss.as_ref()
        .map(|c| vec![s("-X"), s(c.display())])
        .unwrap_or_default()
}

/// `dispcal` arguments for a full calibration: the set in `calibrate-srgb.ps1` and `calibrate-pg.ps1`.
pub fn dispcal_args(p: &DispcalSpec) -> Vec<String> {
    let mut a = vec![
        s("-v"),
        format!("-d{}", p.display),
        format!("-c{}", p.instrument),
    ];
    a.extend(ccss_args(&p.ccss));
    // -Iw and -P: the colorimeter sits in the middle of the display, the patch is drawn there.
    a.extend([
        s("-Iw"),
        s("-P"),
        s("0.5,0.5,1.5"),
        s("-m"),
        s("-w"),
        format!("{},{}", p.white_xy[0], p.white_xy[1]),
    ]);
    if let Some(n) = p.nits {
        a.extend([s("-b"), s(n)]);
    }
    match p.curve {
        Curve::Power(g) => a.extend([s("-g"), s(g)]),
        Curve::Bt1886(g) => a.extend([s("-G"), s(g), s("-f"), s("0")]),
        Curve::Srgb => a.extend([s("-g"), s("s")]),
    }
    a.push(format!("-q{}", p.quality));
    if let Some(prof) = &p.profile {
        a.extend([s("-o"), s(prof.display())]);
    }
    a.push(s(p.out_base.display()));
    a
}

/// `dispcal -u`: update an existing calibration (rewrites the .cal only; see [`iccvcgt_args`]).
pub fn dispcal_update_args(
    display: u32,
    instrument: u32,
    ccss: &Option<PathBuf>,
    quality: char,
    base: &Path,
) -> Vec<String> {
    let mut a = vec![s("-v"), format!("-d{display}"), format!("-c{instrument}")];
    a.extend(ccss_args(ccss));
    a.extend([
        s("-Iw"),
        s("-P"),
        s("0.5,0.5,1.5"),
        s("-m"),
        format!("-q{quality}"),
        s("-u"),
        s(base.display()),
    ]);
    a
}

/// `dispread`: measure a patch set (`<base>.ti1`) into `<base>.ti3`, the rest of the screen black.
pub fn dispread_args(
    display: u32,
    instrument: u32,
    ccss: &Option<PathBuf>,
    base: &Path,
) -> Vec<String> {
    let mut a = vec![format!("-d{display}"), format!("-c{instrument}")];
    a.extend(ccss_args(ccss));
    a.extend([
        s("-Iw"),
        s("-P"),
        s("0.5,0.5,1.5"),
        s("-F"),
        s(base.display()),
    ]);
    a
}

/// `iccvcgt -i`: put a calibration (.cal) into the vcgt of a copy of a profile. `dispcal -u` only rewrites the .cal.
pub fn iccvcgt_args(old_profile: &Path, cal: &Path, new_profile: &Path) -> Vec<String> {
    vec![
        s("-v"),
        s("-i"),
        s(old_profile.display()),
        s(cal.display()),
        s(new_profile.display()),
    ]
}

/// `dispwin -I`: install a profile for the current user.
pub fn dispwin_install_args(display: u32, profile: &Path) -> Vec<String> {
    vec![format!("-d{display}"), s("-I"), s(profile.display())]
}

pub const ENTERS_CALIBRATE: usize = 6;
pub const ENTERS_MEASURE: usize = 4;

/// Run dispcal for a spec; the log lines go to `on_line`. Fails when no .cal was written.
pub fn calibrate(p: &DispcalSpec, on_line: impl FnMut(&str)) -> Result<RunResult> {
    let r = run("dispcal", &dispcal_args(p), ENTERS_CALIBRATE, on_line)?;
    if !p.out_base.with_extension("cal").is_file() {
        bail!("the calibration tool wrote no result; see its log");
    }
    Ok(r)
}

/// Measure a patch set. `ti1` is copied to `<base>.ti1` first, as measure.ps1 does.
pub fn measure(
    display: u32,
    instrument: u32,
    ccss: &Option<PathBuf>,
    ti1: &Path,
    base: &Path,
    on_line: impl FnMut(&str),
) -> Result<RunResult> {
    std::fs::copy(ti1, base.with_extension("ti1")).context("cannot copy the patch set")?;
    let r = run(
        "dispread",
        &dispread_args(display, instrument, ccss, base),
        ENTERS_MEASURE,
        on_line,
    )?;
    if !base.with_extension("ti3").is_file() {
        bail!("the measurement tool wrote no result; see its log");
    }
    Ok(r)
}
