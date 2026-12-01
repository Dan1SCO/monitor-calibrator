//! The USB pattern pack: PNG stills and short Rec. 709 video patterns written to a folder (the stick), plus the list a
//! person steps through with the TV's remote. Every level, size and tool argument comes from `data/patterns.toml`.
//!
//! Stills are full-range sRGB codes (a TV's picture viewer maps them to its own range). The video is made from the same
//! stills by ffmpeg with the colour matrix and range told outright (BT.709, video range), and the colour of the result
//! is decoded again and compared with what BT.709 says it must be.

use super::config::{Patterns, Resolution, Video};
use crate::{paths, png};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// A window of this colour (percent of full, red green blue) on black, covering the window share of the screen.
    Window([f64; 3]),
    /// The whole screen in one colour.
    Field([f64; 3]),
    /// Blocks of these full-range codes side by side.
    Bars(Vec<u32>),
    /// A horizontal ramp from black to white.
    Ramp,
    /// One-pixel stripes of two colours (the full-chroma check).
    Chroma,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub index: usize,
    pub label: String,
    pub file: String,
    pub shape: Shape,
    /// Grey step in percent of white, for the white-balance steps.
    pub ire: Option<f64>,
    /// The white-balance menu controls this step is used with ("two_point", "ten_point", "twenty_point").
    pub menus: Vec<String>,
    /// What to look for, as a text key.
    pub note: Option<String>,
}

fn name_of(i: usize, label: &str) -> String {
    format!("{i:02} {label}")
}

/// The steps of the pack, in the order a person meets them.
pub fn plan(p: &Patterns) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut add =
        |label: String, shape: Shape, ire: Option<f64>, menus: Vec<String>, note: Option<&str>| {
            let index = steps.len() + 1;
            steps.push(Step {
                index,
                file: format!("{}.png", name_of(index, &label)),
                label,
                shape,
                ire,
                menus,
                note: note.map(str::to_string),
            });
        };
    add(
        "Black".into(),
        Shape::Field([0.0; 3]),
        Some(0.0),
        vec![],
        Some("tv_pat_note_black"),
    );
    // Every grey step any menu uses, once, with the menus that use it.
    let mut points: Vec<f64> = p.menu.values().flat_map(|m| m.points.clone()).collect();
    points.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    points.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    for ire in points {
        let menus: Vec<String> = p
            .menu
            .iter()
            .filter(|(_, m)| m.points.iter().any(|x| (x - ire).abs() < 1e-9))
            .map(|(id, _)| id.clone())
            .collect();
        add(
            format!("Grey {ire:.0}%"),
            Shape::Window([ire; 3]),
            Some(ire),
            menus,
            None,
        );
    }
    add(
        "White, whole screen".into(),
        Shape::Field([100.0; 3]),
        Some(100.0),
        vec![],
        Some("tv_pat_note_field"),
    );
    for c in &p.colour {
        add(
            format!("{} 100%", c.name),
            Shape::Window(c.rgb),
            None,
            vec![],
            None,
        );
    }
    add(
        "Near black bars".into(),
        Shape::Bars(p.range.bars_dark.clone()),
        None,
        vec![],
        Some("tv_pat_note_dark"),
    );
    add(
        "Near white bars".into(),
        Shape::Bars(p.range.bars_light.clone()),
        None,
        vec![],
        Some("tv_pat_note_light"),
    );
    add(
        "Ramp".into(),
        Shape::Ramp,
        None,
        vec![],
        Some("tv_pat_note_ramp"),
    );
    add(
        "Chroma stripes".into(),
        Shape::Chroma,
        None,
        vec![],
        Some("tv_pat_note_chroma"),
    );
    steps
}

fn code(pct: f64) -> u8 {
    (pct / 100.0 * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The window's size: `percent` of the area, in the screen's own shape.
pub fn window_size(w: u32, h: u32, percent: f64) -> (u32, u32) {
    let s = (percent / 100.0).sqrt();
    (
        ((f64::from(w) * s).round() as u32).max(1),
        ((f64::from(h) * s).round() as u32).max(1),
    )
}

/// One step as RGB pixels.
pub fn render(p: &Patterns, shape: &Shape, w: u32, h: u32) -> Vec<u8> {
    let (wu, hu) = (w as usize, h as usize);
    let mut px = vec![0u8; wu * hu * 3];
    let fill = |px: &mut [u8], x0: usize, x1: usize, y0: usize, y1: usize, c: [u8; 3]| {
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * wu + x) * 3;
                px[i..i + 3].copy_from_slice(&c);
            }
        }
    };
    match shape {
        Shape::Field(c) => fill(&mut px, 0, wu, 0, hu, [code(c[0]), code(c[1]), code(c[2])]),
        Shape::Window(c) => {
            let (ww, wh) = window_size(w, h, p.window.percent);
            let (x0, y0) = ((wu - ww as usize) / 2, (hu - wh as usize) / 2);
            fill(
                &mut px,
                x0,
                x0 + ww as usize,
                y0,
                y0 + wh as usize,
                [code(c[0]), code(c[1]), code(c[2])],
            );
        }
        Shape::Bars(codes) => {
            let n = codes.len().max(1);
            for (i, c) in codes.iter().enumerate() {
                let v = (*c).min(255) as u8;
                fill(&mut px, i * wu / n, (i + 1) * wu / n, 0, hu, [v, v, v]);
            }
        }
        Shape::Ramp => {
            for x in 0..wu {
                let v = (x * 255 / (wu - 1).max(1)) as u8;
                fill(&mut px, x, x + 1, 0, hu, [v, v, v]);
            }
        }
        Shape::Chroma => {
            let s = p.chroma.stripe_px.max(1) as usize;
            let (x0, x1) = (wu / 4, wu * 3 / 4);
            for x in x0..x1 {
                let c = if ((x - x0) / s).is_multiple_of(2) {
                    p.chroma.fg
                } else {
                    p.chroma.bg
                };
                fill(&mut px, x, x + 1, hu / 4, hu * 3 / 4, c);
            }
        }
    }
    px
}

// ---- the pack ---------------------------------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct PackReport {
    pub folder: PathBuf,
    pub stills: usize,
    pub list_file: PathBuf,
    pub video: Option<PathBuf>,
    /// Why there is no video, or what the colour check found.
    pub video_note: Option<String>,
    pub app_folder: Option<PathBuf>,
}

fn resolution<'a>(p: &'a Patterns, name: &str) -> Result<&'a Resolution> {
    p.resolution
        .iter()
        .find(|r| r.name == name)
        .with_context(|| format!("no size called {name} in patterns.toml"))
}

/// Where ffmpeg is: on the path, or in the stick's tools folder.
pub fn find_ffmpeg(v: &Video) -> Option<PathBuf> {
    for t in &v.tools {
        let local = paths::stick_root()
            .join("tools")
            .join(paths::platform_dir())
            .join(if cfg!(windows) {
                format!("{t}.exe")
            } else {
                t.clone()
            });
        if local.is_file() {
            return Some(local);
        }
        let probe = Command::new(t)
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if probe.is_ok_and(|s| s.success()) {
            return Some(PathBuf::from(t));
        }
    }
    None
}

/// Write the stills (and the video when asked and possible) into `out`, in one folder per size. Returns what was made.
pub fn write_pack(
    p: &Patterns,
    out: &Path,
    size: &str,
    with_video: bool,
    app_source: Option<&Path>,
) -> Result<PackReport> {
    let res = resolution(p, size)?;
    let folder = out.join(&p.folder).join(&res.name);
    fs::create_dir_all(&folder).with_context(|| format!("cannot make {}", folder.display()))?;
    let steps = plan(p);
    for s in &steps {
        let px = render(p, &s.shape, res.width, res.height);
        png::write(&folder.join(&s.file), res.width, res.height, 3, &px)?;
    }
    let list_file = folder.join("Pattern list.json");
    fs::write(&list_file, serde_json::to_string_pretty(&steps)?)?;
    let mut rep = PackReport {
        folder: folder.clone(),
        stills: steps.len(),
        list_file,
        ..PackReport::default()
    };
    if with_video {
        match make_video(p, &steps, &folder, res) {
            Ok((file, note)) => {
                rep.video = Some(file);
                rep.video_note = Some(note);
            }
            Err(e) => rep.video_note = Some(format!("{e:#}")),
        }
    }
    if let Some(src) = app_source
        && src.is_dir()
    {
        let dst = out.join(&p.folder).join("Patch web app");
        fs::create_dir_all(&dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            if e.file_type()?.is_file() {
                fs::copy(e.path(), dst.join(e.file_name()))?;
            }
        }
        rep.app_folder = Some(dst);
    }
    Ok(rep)
}

/// The BT.709 video-range (Y, Cb, Cr) of a full-range RGB colour in percent.
pub fn bt709_limited(rgb_pct: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = [rgb_pct[0] / 100.0, rgb_pct[1] / 100.0, rgb_pct[2] / 100.0];
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let cb = (b - y) / 1.8556;
    let cr = (r - y) / 1.5748;
    [16.0 + 219.0 * y, 128.0 + 224.0 * cb, 128.0 + 224.0 * cr]
}

fn make_video(
    p: &Patterns,
    steps: &[Step],
    folder: &Path,
    res: &Resolution,
) -> Result<(PathBuf, String)> {
    let v = &p.video;
    let ffmpeg = find_ffmpeg(v).context("ffmpeg was not found on the path or in the tools folder: the stills are made, the video is not")?;
    let out_name = format!("Rec709 patterns {}.mp4", res.name);
    // The still list (relative names, run from the folder, so no drive letter or quote trouble) and the chapters, so the
    // remote's next and previous keys step through the patterns.
    let mut list = String::new();
    let mut meta = String::from(";FFMETADATA1\n");
    let ms = (v.seconds_per_step * 1000.0) as u64;
    for (i, s) in steps.iter().enumerate() {
        list.push_str(&format!(
            "file '../{}/{}'\nduration {}\n",
            res.name, s.file, v.seconds_per_step
        ));
        meta.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={}\n",
            i as u64 * ms,
            (i as u64 + 1) * ms,
            s.label
        ));
    }
    if let Some(last) = steps.last() {
        list.push_str(&format!("file '../{}/{}'\n", res.name, last.file));
    }
    // The two helper files go in a Work folder beside the sizes, not in the folder the person copies to the stick.
    let work = folder
        .parent()
        .context("the pattern folder has no parent")?
        .join("Work");
    fs::create_dir_all(&work)?;
    fs::write(work.join("video list.txt"), list)?;
    fs::write(work.join("video chapters.txt"), meta)?;
    let mut args: Vec<String> = [
        "-y",
        "-loglevel",
        "error",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        "video list.txt",
        "-i",
        "video chapters.txt",
        "-map_metadata",
        "1",
        "-vf",
    ]
    .map(String::from)
    .to_vec();
    args.push(v.filter.clone());
    args.extend(["-r".to_string(), v.fps.to_string()]);
    args.extend(v.encode.iter().cloned());
    args.push(format!("../{}/{out_name}", res.name));
    let st = Command::new(&ffmpeg)
        .args(&args)
        .current_dir(&work)
        .output()
        .context("cannot start ffmpeg")?;
    if !st.status.success() {
        bail!(
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&st.stderr).trim()
        );
    }
    let file = folder.join(&out_name);
    let note = check_video_colour(p, steps, &ffmpeg, &file, res)?;
    Ok((file, note))
}

/// Decode a frame of the colour patch back and compare its Y, Cb, Cr with what BT.709 video range says it must be.
pub fn check_video_colour(
    p: &Patterns,
    steps: &[Step],
    ffmpeg: &Path,
    video: &Path,
    res: &Resolution,
) -> Result<String> {
    let v = &p.video;
    let which = steps
        .iter()
        .find(|s| s.label.starts_with(&v.check_colour))
        .context("no colour step to check")?;
    let Shape::Window(rgb) = which.shape else {
        bail!("the check colour step is not a window");
    };
    let at = (which.index - 1) as f64 * v.seconds_per_step + v.seconds_per_step / 2.0;
    let out = Command::new(ffmpeg)
        .args(["-loglevel", "error", "-ss", &format!("{at:.3}"), "-i"])
        .arg(video)
        .args([
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ])
        .output()
        .context("cannot decode the video back")?;
    let (w, h) = (res.width as usize, res.height as usize);
    let raw = out.stdout;
    if raw.len() < w * h * 3 / 2 {
        bail!("the decoded frame is too short ({} bytes)", raw.len());
    }
    let (cx, cy) = (w / 2, h / 2);
    let y = f64::from(raw[cy * w + cx]);
    let cb = f64::from(raw[w * h + (cy / 2) * (w / 2) + cx / 2]);
    let cr = f64::from(raw[w * h + (w / 2) * (h / 2) + (cy / 2) * (w / 2) + cx / 2]);
    let want = bt709_limited(rgb);
    let worst = [y - want[0], cb - want[1], cr - want[2]]
        .iter()
        .fold(0.0f64, |m, d| m.max(d.abs()));
    let text = format!(
        "{} decoded Y {y:.0} Cb {cb:.0} Cr {cr:.0}, BT.709 video range wants {:.0} {:.0} {:.0} (off by {worst:.1})",
        v.check_colour, want[0], want[1], want[2]
    );
    if worst > v.check_tolerance {
        bail!("the video's colours are wrong: {text}");
    }
    Ok(text)
}

/// The remote-stepping script: for each step, what the person presses and what to expect. Text keys only.
pub fn remote_list(steps: &[Step]) -> Vec<(usize, String, Option<String>)> {
    steps
        .iter()
        .map(|s| (s.index, s.label.clone(), s.note.clone()))
        .collect()
}
