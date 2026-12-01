//! ArgyllCMS as child processes: a runner and one wrapper per tool, with the argument sets of the seed scripts.

use crate::{display::Display, paths};
use anyhow::{Context, Result, bail};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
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
    on_line: impl FnMut(&str),
) -> Result<RunResult> {
    run_with(tool, args, enters, None, on_line)
}

/// [`run`] that stops the tool (kills it) when `cancel` becomes true.
pub fn run_with(
    tool: &str,
    args: &[String],
    enters: usize,
    cancel: Option<&AtomicBool>,
    on_line: impl FnMut(&str),
) -> Result<RunResult> {
    run_env(tool, args, enters, cancel, &[], on_line)
}

/// The tools that read the colorimeter (a usage listing with `-?` does not).
fn uses_meter(tool: &str, args: &[String]) -> bool {
    matches!(tool, "dispcal" | "dispread" | "spotread") && !args.iter().any(|a| a == "-?")
}

/// [`run_with`] with extra environment variables (Argyll's settle times). A tool that reads the colorimeter holds the
/// meter lock while it runs; output saying the meter was busy becomes the plain sentence.
pub fn run_env(
    tool: &str,
    args: &[String],
    enters: usize,
    cancel: Option<&AtomicBool>,
    env: &[(&str, String)],
    on_line: impl FnMut(&str),
) -> Result<RunResult> {
    let _lock = if uses_meter(tool, args) {
        Some(crate::measuring::MeterLock::take()?)
    } else {
        None
    };
    let r = run_child(tool, args, enters, cancel, env, on_line)?;
    if !r.ok()
        && let Some(words) = crate::measuring::friendly_error(&r.lines)
    {
        bail!(words);
    }
    Ok(r)
}

fn run_child(
    tool: &str,
    args: &[String],
    enters: usize,
    cancel: Option<&AtomicBool>,
    env: &[(&str, String)],
    mut on_line: impl FnMut(&str),
) -> Result<RunResult> {
    let exe = paths::argyll_tool(tool)?;
    let mut cmd = Command::new(&exe);
    cmd.args(args)
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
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
    // A child must not outlive this program (Windows does not stop children of a closed program).
    crate::sys::tie_to_this_program(&child);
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
    loop {
        // Checked on every pass, so a tool that prints all the time can still be stopped.
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            let _ = child.kill();
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(l) => {
                on_line(&l);
                lines.push(l);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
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
    /// The `-Q` observer (see `observer.rs`); None is the colorimeter's own, CIE 1931 2 degrees.
    pub observer: Option<String>,
    pub white_xy: [f64; 2],
    pub curve: Curve,
    pub nits: Option<f64>,
    /// v, l, m or h.
    pub quality: char,
    /// Output base name (the .cal is written beside it).
    pub out_base: PathBuf,
    /// Also write a matrix/shaper profile here.
    pub profile: Option<PathBuf>,
    /// The profile's description, which Windows and macOS show in their colour settings (`-O`; `-D` is debug output).
    pub description: Option<String>,
    /// Where the patch is drawn and how big (`-P ho,vo,ss`): where the meter sits.
    pub patch: (f64, f64, f64),
    /// The rest of the screen black (`-F`); off while the kit's own surround covers the screen.
    pub fill_black: bool,
    /// A television: the slower settle times of `[settle.tv]`.
    pub tv: bool,
}

/// The middle of the screen, Argyll's patch at 1.5 times its normal size.
pub const PATCH_CENTRE: (f64, f64, f64) = (0.5, 0.5, 1.5);

fn patch_arg(p: (f64, f64, f64)) -> String {
    format!("{},{},{}", p.0, p.1, p.2)
}

fn s(v: impl ToString) -> String {
    v.to_string()
}

/// The correction file (`-X`) and, with it, the observer (`-Q`): Argyll only applies an observer to a colorimeter that
/// works from a spectral correction, so none is sent without one.
fn ccss_args(ccss: &Option<PathBuf>, observer: &Option<String>) -> Vec<String> {
    let mut a: Vec<String> = ccss
        .as_ref()
        .map(|c| vec![s("-X"), s(c.display())])
        .unwrap_or_default();
    if let (Some(_), Some(o)) = (ccss, observer) {
        a.extend([s("-Q"), o.clone()]);
    }
    a
}

/// `dispcal` arguments for a full calibration: the set in `calibrate-srgb.ps1` and `calibrate-pg.ps1`.
pub fn dispcal_args(p: &DispcalSpec) -> Vec<String> {
    let mut a = vec![
        s("-v"),
        format!("-d{}", p.display),
        format!("-c{}", p.instrument),
    ];
    a.extend(ccss_args(&p.ccss, &p.observer));
    // -Iw and -P: the patch is drawn where the colorimeter sits; -F blacks out the rest unless the kit covers it.
    a.extend([s("-Iw"), s("-P"), patch_arg(p.patch)]);
    if p.fill_black {
        a.push(s("-F"));
    }
    a.extend([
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
        if let Some(d) = &p.description {
            a.extend([s("-O"), d.clone()]);
        }
    }
    a.push(s(p.out_base.display()));
    a
}

/// `dispcal -u`: update an existing calibration (rewrites the .cal only; see [`iccvcgt_args`]).
pub fn dispcal_update_args(
    display: u32,
    instrument: u32,
    ccss: &Option<PathBuf>,
    observer: &Option<String>,
    quality: char,
    patch: (f64, f64, f64),
    base: &Path,
) -> Vec<String> {
    let mut a = vec![s("-v"), format!("-d{display}"), format!("-c{instrument}")];
    a.extend(ccss_args(ccss, observer));
    a.extend([
        s("-Iw"),
        s("-P"),
        patch_arg(patch),
        s("-F"),
        s("-m"),
        format!("-q{quality}"),
        s("-u"),
        s(base.display()),
    ]);
    a
}

/// How one `dispread` run is set up.
#[derive(Debug, Clone)]
pub struct ReadOpts {
    /// The rest of the screen black (`-F`). Off for the black-on-white test of automatic dimming.
    pub fill_black: bool,
    /// A calibration (.cal) applied to the display while measuring (`-k`).
    pub cal: Option<PathBuf>,
    /// Patch size in percent of the screen.
    pub patch_size: f64,
    /// Where the patch is drawn (`-P`): 0 is left or top, 1 is right or bottom. The middle by default.
    pub position: (f64, f64),
    /// The `-Q` observer; None is the colorimeter's own, CIE 1931 2 degrees.
    pub observer: Option<String>,
    /// A television: the slower settle times of `[settle.tv]`.
    pub tv: bool,
}

impl Default for ReadOpts {
    fn default() -> Self {
        ReadOpts {
            fill_black: true,
            cal: None,
            patch_size: 1.5,
            position: (0.5, 0.5),
            observer: None,
            tv: false,
        }
    }
}

fn settle_env(tv: bool) -> Vec<(&'static str, String)> {
    crate::measuring::config()
        .map(|c| c.settle_env(tv))
        .unwrap_or_default()
}

/// `dispread`: measure a patch set (`<base>.ti1`) into `<base>.ti3`.
pub fn dispread_args(
    display: u32,
    instrument: u32,
    ccss: &Option<PathBuf>,
    base: &Path,
    o: &ReadOpts,
) -> Vec<String> {
    let mut a = vec![format!("-d{display}"), format!("-c{instrument}")];
    a.extend(ccss_args(ccss, &o.observer));
    a.extend([
        s("-Iw"),
        s("-P"),
        format!("{},{},{}", o.position.0, o.position.1, o.patch_size),
    ]);
    if o.fill_black {
        a.push(s("-F"));
    }
    if let Some(cal) = &o.cal {
        a.extend([s("-k"), s(cal.display())]);
    }
    a.push(s(base.display()));
    a
}

/// A colorimeter Argyll can use (its list also names serial ports and other devices).
pub fn is_colorimeter(text: &str) -> bool {
    let t = text.to_lowercase();
    !t.starts_with("/dev/")
        && !t.starts_with("com")
        && [
            "i1",
            "colormunki",
            "colorchecker",
            "calibrite",
            "spyder",
            "display",
        ]
        .iter()
        .any(|k| t.contains(k))
}

/// `dispwin -U`: remove an installed profile for the current user.
pub fn dispwin_uninstall_args(display: u32, profile: &Path) -> Vec<String> {
    vec![
        format!("-d{display}"),
        s("-S"),
        s("u"),
        s("-U"),
        s(profile.display()),
    ]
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

/// `dispwin -S u -I`: install a profile for the current user only, so no administrator is needed.
pub fn dispwin_install_args(display: u32, profile: &Path) -> Vec<String> {
    vec![
        format!("-d{display}"),
        s("-S"),
        s("u"),
        s("-I"),
        s(profile.display()),
    ]
}

/// Write a straight-line calibration (no correction) in Argyll's .cal format. `dispread -k` with it measures through
/// no curve at all, so a curve the video card already holds cannot bias the brightness and white loops.
pub fn write_linear_cal(path: &Path) -> Result<()> {
    use std::fmt::Write as _;
    let mut t = String::from(
        "CAL    \n\nDESCRIPTOR \"Linear calibration for measuring\"\nORIGINATOR \"Monitor Calibrator\"\nDEVICE_CLASS \"DISPLAY\"\nCOLOR_REP \"RGB\"\n\nNUMBER_OF_FIELDS 4\nBEGIN_DATA_FORMAT\nRGB_I RGB_R RGB_G RGB_B\nEND_DATA_FORMAT\n\nNUMBER_OF_SETS 256\nBEGIN_DATA\n",
    );
    for i in 0..256 {
        let v = f64::from(i) / 255.0;
        let _ = writeln!(t, "{v:.8} {v:.8} {v:.8} {v:.8}");
    }
    t.push_str("END_DATA\n");
    std::fs::write(path, t).with_context(|| format!("cannot write {}", path.display()))
}

pub const ENTERS_CALIBRATE: usize = 6;
pub const ENTERS_MEASURE: usize = 4;

/// Run dispcal for a spec; the log lines go to `on_line`. Fails when no .cal was written.
pub fn calibrate(
    p: &DispcalSpec,
    cancel: Option<&AtomicBool>,
    on_line: impl FnMut(&str),
) -> Result<RunResult> {
    if let Some(other) = crate::sys::meter_in_use() {
        bail!(
            "the colorimeter is in use by another program ({other}). Wait for it to finish, then try again"
        );
    }
    let r = run_env(
        "dispcal",
        &dispcal_args(p),
        ENTERS_CALIBRATE,
        cancel,
        &settle_env(p.tv),
        on_line,
    )?;
    if !p.out_base.with_extension("cal").is_file() {
        bail!("the calibration tool wrote no result; see its log");
    }
    Ok(r)
}

/// One patch-set measurement: which display and instrument, and where the files go.
pub struct Measurement<'a> {
    pub display: u32,
    pub instrument: u32,
    pub ccss: &'a Option<PathBuf>,
    /// The patch set; copied to `<base>.ti1` first, as measure.ps1 does.
    pub ti1: &'a Path,
    pub base: &'a Path,
    pub opts: &'a ReadOpts,
}

/// Measure a patch set into `<base>.ti3`.
pub fn measure(
    m: &Measurement,
    cancel: Option<&AtomicBool>,
    on_line: impl FnMut(&str),
) -> Result<RunResult> {
    let base = m.base;
    if let Some(other) = crate::sys::meter_in_use() {
        bail!(
            "the colorimeter is in use by another program ({other}). Wait for it to finish, then try again"
        );
    }
    std::fs::copy(m.ti1, base.with_extension("ti1")).context("cannot copy the patch set")?;
    let r = run_env(
        "dispread",
        &dispread_args(m.display, m.instrument, m.ccss, base, m.opts),
        ENTERS_MEASURE,
        cancel,
        &settle_env(m.opts.tv),
        on_line,
    )?;
    if !base.with_extension("ti3").is_file() {
        let tail: Vec<&str> = r
            .lines
            .iter()
            .rev()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .take(3)
            .collect();
        bail!(
            "the measurement tool wrote no result. It said: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" / ")
        );
    }
    Ok(r)
}
