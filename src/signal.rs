//! The signal check: a USB capture device (UVC) reads a 16-step grey wedge that a console, a streamer or a computer shows,
//! and the readings say whether the levels arrive intact. All numbers are in `data/signal.toml`.
//!
//! What it reads: the brightness (Y) values the device delivers, taken as they come out of the device (ffmpeg is asked for
//! the device's own uncompressed format and writes the frame without converting it, so no range conversion hides what
//! is being measured). The verdict is about the picture arriving at the capture device. It cannot prove what the source
//! sent, because a capture device may change the range itself, and a compressed (MJPEG) device has already chosen one.

use crate::{
    data::read_toml,
    paths, png,
    tv::{config as tvconfig, patterns as tvpat},
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Deserialize)]
pub struct Wedge {
    pub codes: Vec<u32>,
    pub width: u32,
    pub height: u32,
    pub file: String,
    pub folder: String,
    pub video_seconds: u32,
    pub sample_width_share: f64,
    pub sample_height_share: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CaptureCfg {
    pub frames: u32,
    pub timeout_seconds: u64,
    pub formats: Vec<String>,
    pub list_windows: Vec<String>,
    pub list_macos: Vec<String>,
    pub skip_names: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VerdictCfg {
    pub tolerance: f64,
    pub video_black: f64,
    pub video_white: f64,
    pub full_black: f64,
    pub full_white: f64,
    pub dark_pair: [u32; 2],
    pub light_pair: [u32; 2],
    pub merge_share: f64,
    pub min_span: f64,
    pub order_tolerance: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub wedge: Wedge,
    pub capture: CaptureCfg,
    pub verdict: VerdictCfg,
}

pub fn config() -> Result<Config> {
    let c: Config = read_toml(&paths::data_dir().join("signal.toml"))?;
    if c.wedge.codes.len() < 4 || c.wedge.codes.windows(2).any(|w| w[0] >= w[1]) {
        bail!("signal.toml: the wedge codes must rise, and there must be at least four");
    }
    for pair in [c.verdict.dark_pair, c.verdict.light_pair] {
        if pair.iter().any(|p| !c.wedge.codes.contains(p)) {
            bail!("signal.toml: the dark and light pairs must be steps of the wedge");
        }
    }
    Ok(c)
}

// ---- the picture ------------------------------------------------------------------------------------------------

/// The wedge as RGB pixels: the steps side by side, full height, each a flat block.
pub fn render(c: &Wedge) -> Vec<u8> {
    let (w, h) = (c.width as usize, c.height as usize);
    let n = c.codes.len();
    let mut px = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let v = c.codes[(x * n / w).min(n - 1)].min(255) as u8;
            let i = (y * w + x) * 3;
            px[i..i + 3].copy_from_slice(&[v, v, v]);
        }
    }
    px
}

/// What `write_wedge` made.
#[derive(Debug, Default)]
pub struct WedgeFiles {
    pub picture: PathBuf,
    pub video: Option<PathBuf>,
    pub video_note: Option<String>,
}

/// Write the wedge picture, and its Rec. 709 video when ffmpeg is found, into `out`.
pub fn write_wedge(cfg: &Config, out: &Path) -> Result<WedgeFiles> {
    std::fs::create_dir_all(out).with_context(|| format!("cannot make {}", out.display()))?;
    let picture = out.join(format!("{}.png", cfg.wedge.file));
    png::write(
        &picture,
        cfg.wedge.width,
        cfg.wedge.height,
        3,
        &render(&cfg.wedge),
    )?;
    let mut files = WedgeFiles {
        picture: picture.clone(),
        ..WedgeFiles::default()
    };
    let pats = tvconfig::patterns()?;
    let Some(ffmpeg) = tvpat::find_ffmpeg(&pats.video) else {
        files.video_note =
            Some("ffmpeg was not found: the picture is written, the video is not".into());
        return Ok(files);
    };
    let video = out.join(format!("{} Rec709.mp4", cfg.wedge.file));
    let mut args: Vec<String> = [
        "-y",
        "-loglevel",
        "error",
        "-loop",
        "1",
        "-framerate",
        &pats.video.fps.to_string(),
        "-t",
        &cfg.wedge.video_seconds.to_string(),
        "-i",
    ]
    .map(String::from)
    .to_vec();
    args.push(picture.display().to_string());
    args.extend(["-vf".to_string(), pats.video.filter.clone()]);
    args.extend(pats.video.encode.iter().cloned());
    args.push(video.display().to_string());
    let r = run(&ffmpeg, &args, Duration::from_secs(120))?;
    if r.ok {
        files.video = Some(video);
    } else {
        files.video_note = Some(format!("ffmpeg failed: {}", r.stderr.trim()));
    }
    Ok(files)
}

// ---- running ffmpeg ---------------------------------------------------------------------------------------------

struct Run {
    ok: bool,
    stdout: Vec<u8>,
    stderr: String,
}

/// Run ffmpeg, collecting both outputs, and stop it when `timeout` passes.
fn run(ffmpeg: &Path, args: &[String], timeout: Duration) -> Result<Run> {
    let mut child = Command::new(ffmpeg)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("cannot start {}", ffmpeg.display()))?;
    let mut out = child.stdout.take().context("no output pipe")?;
    let mut err = child.stderr.take().context("no error pipe")?;
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break Some(s);
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stdout = t_out.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&t_err.join().unwrap_or_default()).into_owned();
    Ok(Run {
        ok: status.is_some_and(|s| s.success()),
        stdout,
        stderr,
    })
}

fn ffmpeg_path() -> Result<PathBuf> {
    let pats = tvconfig::patterns()?;
    tvpat::find_ffmpeg(&pats.video).context(
        "ffmpeg was not found: run prepare-stick (Windows), or install it with Homebrew (Mac: brew install ffmpeg)",
    )
}

// ---- the devices ------------------------------------------------------------------------------------------------

/// Read ffmpeg's device list text and pick out the video devices. `dshow` lists them as `"Name" (video)`; avfoundation
/// as `[0] Name` under "video devices".
pub fn parse_devices(text: &str, skip: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_video = false;
    for line in text.lines() {
        let l = line.trim();
        let body = l.find("] ").map_or(l, |i| l[i + 2..].trim());
        if body.contains("video devices") {
            in_video = true;
            continue;
        }
        if body.contains("audio devices") {
            in_video = false;
            continue;
        }
        if body.starts_with("Alternative name") {
            continue;
        }
        let name = if let (Some(a), true) = (body.find('"'), body.contains("(video")) {
            body[a + 1..].split('"').next().map(str::to_string)
        } else if let (Some(a), true) = (body.find('"'), in_video && !body.contains("(audio")) {
            body[a + 1..].split('"').next().map(str::to_string)
        } else if in_video && let Some(rest) = body.strip_prefix('[') {
            // avfoundation: "[0] FaceTime HD Camera"
            rest.split_once("] ").map(|(_, n)| n.trim().to_string())
        } else {
            None
        };
        if let Some(n) = name
            && !n.is_empty()
            && !skip.iter().any(|s| n.starts_with(s.as_str()))
            && !out.contains(&n)
        {
            out.push(n);
        }
    }
    out
}

/// The capture devices this computer has. Only lists them: nothing is opened or read.
pub fn devices(cfg: &Config) -> Result<Vec<String>> {
    let ffmpeg = ffmpeg_path()?;
    let args = if cfg!(windows) {
        &cfg.capture.list_windows
    } else {
        &cfg.capture.list_macos
    };
    let r = run(&ffmpeg, args, Duration::from_secs(20))?;
    Ok(parse_devices(&r.stderr, &cfg.capture.skip_names))
}

// ---- reading a frame --------------------------------------------------------------------------------------------

/// One frame's brightness values, and what the device said about itself.
#[derive(Debug, Clone)]
pub struct Frame {
    pub y: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// The device's pixel format name ("yuyv422"), or "mjpeg" for a compressed device.
    pub format: String,
    pub fps: Option<f64>,
}

/// The size of a frame in bytes in a raw format.
fn frame_bytes(fmt: &str, w: usize, h: usize) -> Option<usize> {
    match fmt {
        "yuyv422" | "uyvy422" => Some(w * h * 2),
        "nv12" | "yuv420p" | "yuvj420p" => Some(w * h * 3 / 2),
        _ => None,
    }
}

/// The brightness plane of a raw frame.
pub fn luma(raw: &[u8], fmt: &str, w: usize, h: usize) -> Result<Vec<u8>> {
    let need = frame_bytes(fmt, w, h).with_context(|| format!("the format {fmt} is not known"))?;
    if raw.len() < need {
        bail!("the frame is too short ({} of {need} bytes)", raw.len());
    }
    Ok(match fmt {
        "yuyv422" => raw[..need].iter().step_by(2).copied().collect(),
        "uyvy422" => raw[1..need].iter().step_by(2).copied().collect(),
        _ => raw[..w * h].to_vec(),
    })
}

/// The picture size and rate of the first video stream line of ffmpeg's report.
pub fn parse_stream(text: &str) -> Option<(usize, usize, Option<f64>)> {
    let line = text
        .lines()
        .find(|l| l.contains("Stream #0:0") && l.contains("Video:"))?;
    let after = &line[line.find("Video:")? + 6..];
    let mut size = None;
    let mut fps = None;
    for tok in after.split(',') {
        let t = tok.trim();
        let first = t.split_whitespace().next().unwrap_or("");
        if size.is_none()
            && let Some((a, b)) = first.split_once('x')
            && let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>())
        {
            size = Some((a, b));
        }
        if let Some(n) = t.strip_suffix(" fps")
            && let Ok(f) = n.trim().parse::<f64>()
        {
            fps = Some(f);
        }
    }
    size.map(|(w, h)| (w, h, fps))
}

fn input_args(device: &str) -> (Vec<String>, bool) {
    if cfg!(windows) {
        (vec!["-f".into(), "dshow".into()], true)
    } else {
        let _ = device;
        (vec!["-f".into(), "avfoundation".into()], false)
    }
}

/// Read one frame from a capture device, asking for each format in `cfg.capture.formats` until one works.
pub fn capture(cfg: &Config, device: &str) -> Result<Frame> {
    let ffmpeg = ffmpeg_path()?;
    let (head, dshow) = input_args(device);
    let target = if dshow {
        format!("video={device}")
    } else {
        format!("{device}:none")
    };
    let last = cfg.capture.frames.saturating_sub(1);
    let mut why: Vec<String> = Vec::new();
    for fmt in &cfg.capture.formats {
        let mjpeg = fmt == "mjpeg";
        if mjpeg && !dshow {
            continue;
        }
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "info"]
            .map(String::from)
            .to_vec();
        args.extend(head.iter().cloned());
        args.extend(if mjpeg {
            ["-vcodec".to_string(), "mjpeg".to_string()]
        } else {
            ["-pixel_format".to_string(), fmt.clone()]
        });
        args.extend(["-i".to_string(), target.clone()]);
        // One frame, the last of those asked for, written as it is (the output format is the input's).
        args.extend([
            "-vf".to_string(),
            format!("select=eq(n\\,{last})"),
            "-frames:v".to_string(),
            "1".to_string(),
            "-fps_mode".to_string(),
            "passthrough".to_string(),
            "-f".to_string(),
            "rawvideo".to_string(),
            "-pix_fmt".to_string(),
            if mjpeg {
                "yuvj420p".to_string()
            } else {
                fmt.clone()
            },
            "-".to_string(),
        ]);
        let r = run(
            &ffmpeg,
            &args,
            Duration::from_secs(cfg.capture.timeout_seconds),
        )?;
        let out_fmt = if mjpeg { "yuvj420p" } else { fmt.as_str() };
        if let Some((w, h, fps)) = parse_stream(&r.stderr)
            && let Ok(y) = luma(&r.stdout, out_fmt, w, h)
        {
            return Ok(Frame {
                y,
                width: w,
                height: h,
                format: fmt.clone(),
                fps,
            });
        }
        let line = r
            .stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("no answer");
        why.push(format!("{fmt}: {}", line.trim()));
    }
    bail!(
        "the device gave no picture in any format ({})",
        why.join("; ")
    )
}

// ---- the verdict ------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    /// Black near 16 and white near 235: video range, what a capture device normally delivers.
    Video,
    /// Black near 0 and white near 255.
    Full,
    /// The ends are at neither range (for example black at 16 and white at 255).
    Odd,
    /// The picture is not the grey steps (flat, or the steps do not rise).
    NotWedge,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub code: u32,
    pub read: f64,
    /// What the step reads when the levels arrive as the full range, and as video range.
    pub if_full: f64,
    pub if_video: f64,
}

#[derive(Debug, Clone)]
pub struct Findings {
    pub rows: Vec<Row>,
    pub range: Range,
    /// The darkest steps run together.
    pub crushed: bool,
    /// The lightest steps run together.
    pub clipped: bool,
    pub black: f64,
    pub white: f64,
    pub size: (usize, usize),
    pub format: String,
    pub fps: Option<f64>,
    /// A compressed device: its own encoder has already chosen a range.
    pub less_certain: bool,
}

impl Findings {
    /// The levels arrive intact: a known range and no steps run together.
    pub fn ok(&self) -> bool {
        matches!(self.range, Range::Video | Range::Full) && !self.crushed && !self.clipped
    }
}

fn median(vals: &[u8]) -> f64 {
    let mut hist = [0usize; 256];
    for &v in vals {
        hist[v as usize] += 1;
    }
    let half = vals.len() / 2;
    let mut acc = 0;
    for (v, n) in hist.iter().enumerate() {
        acc += n;
        if acc > half {
            return v as f64;
        }
    }
    0.0
}

/// Where each step's sample box is, as fractions of the picture (left, right, top, bottom).
pub fn sample_boxes(w: &Wedge) -> Vec<[f64; 4]> {
    let n = w.codes.len() as f64;
    let (sw, sh) = (w.sample_width_share, w.sample_height_share);
    (0..w.codes.len())
        .map(|i| {
            let i = i as f64;
            [
                (i + (1.0 - sw) / 2.0) / n,
                (i + (1.0 + sw) / 2.0) / n,
                (1.0 - sh) / 2.0,
                (1.0 + sh) / 2.0,
            ]
        })
        .collect()
}

/// Read the steps out of a frame's brightness values and say what arrives.
pub fn analyse(cfg: &Config, f: &Frame) -> Findings {
    let v = &cfg.verdict;
    let scale = (v.video_white - v.video_black) / (v.full_white - v.full_black);
    let mut rows = Vec::new();
    for (code, b) in cfg.wedge.codes.iter().zip(sample_boxes(&cfg.wedge)) {
        let (x0, x1) = (
            (b[0] * f.width as f64) as usize,
            ((b[1] * f.width as f64) as usize).max(1),
        );
        let (y0, y1) = (
            (b[2] * f.height as f64) as usize,
            ((b[3] * f.height as f64) as usize).max(1),
        );
        let mut vals = Vec::with_capacity((x1 - x0.min(x1)) * (y1 - y0.min(y1)));
        for y in y0..y1.min(f.height) {
            let row = &f.y[y * f.width..(y + 1) * f.width];
            vals.extend_from_slice(&row[x0.min(f.width)..x1.min(f.width)]);
        }
        rows.push(Row {
            code: *code,
            read: median(&vals),
            if_full: f64::from(*code),
            if_video: v.video_black + f64::from(*code) * scale,
        });
    }
    let first = rows.first().map_or(0.0, |r| r.read);
    let last = rows.last().map_or(0.0, |r| r.read);
    let wrong_way = rows
        .windows(2)
        .any(|p| p[1].read < p[0].read - v.order_tolerance);
    let by_code = |c: u32| rows.iter().find(|r| r.code == c).map_or(0.0, |r| r.read);
    let merged = |p: [u32; 2]| {
        let want = f64::from(p[1] - p[0]) * scale;
        by_code(p[1]) - by_code(p[0]) < want * v.merge_share
    };
    let near = |a: f64, b: f64| (a - b).abs() <= v.tolerance;
    let (crushed, clipped) = (merged(v.dark_pair), merged(v.light_pair));
    let range = if last - first < v.min_span || wrong_way {
        Range::NotWedge
    } else if near(first, v.video_black) && near(last, v.video_white) {
        Range::Video
    } else if near(first, v.full_black) && near(last, v.full_white) {
        Range::Full
    } else {
        Range::Odd
    };
    Findings {
        rows,
        range,
        crushed: range != Range::NotWedge && crushed,
        clipped: range != Range::NotWedge && clipped,
        black: first,
        white: last,
        size: (f.width, f.height),
        format: f.format.clone(),
        fps: f.fps,
        less_certain: f.format == "mjpeg",
    }
}

/// The wedge as a made-up capture in a raw format, for testing the verdict without a device: the codes are mapped the way
/// `map` says. Used by the command line.
pub fn synthetic(cfg: &Config, w: usize, h: usize, map: impl Fn(u32) -> u8) -> Frame {
    let n = cfg.wedge.codes.len();
    let mut y = vec![0u8; w * h];
    for row in 0..h {
        for x in 0..w {
            y[row * w + x] = map(cfg.wedge.codes[(x * n / w).min(n - 1)]);
        }
    }
    Frame {
        y,
        width: w,
        height: h,
        format: "yuyv422".into(),
        fps: Some(60.0),
    }
}
