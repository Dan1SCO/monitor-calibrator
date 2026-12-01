//! The signal check's commands. `signal-devices` only lists the capture devices; `signal-wedge` writes files;
//! `signal-analyse` works on a raw frame file or a made-up one; `signal-capture` opens a capture device and reads one frame.

use crate::signal::{self, Findings, Frame};
use anyhow::{Context, Result, bail};
use std::path::Path;

pub fn devices() -> Result<()> {
    let cfg = signal::config()?;
    let list = signal::devices(&cfg)?;
    if list.is_empty() {
        println!("no capture devices found");
    }
    for d in list {
        println!("{d}");
    }
    Ok(())
}

pub fn wedge(out: &Path) -> Result<()> {
    let cfg = signal::config()?;
    let f = signal::write_wedge(&cfg, out)?;
    println!("picture: {}", f.picture.display());
    match (&f.video, &f.video_note) {
        (Some(v), _) => println!("video: {}", v.display()),
        (None, Some(n)) => println!("video: not made ({n})"),
        _ => {}
    }
    Ok(())
}

pub fn print(f: &Findings) {
    println!(
        "{}x{} {}{}{}",
        f.size.0,
        f.size.1,
        f.format,
        f.fps.map_or(String::new(), |r| format!(", {r:.0} fps")),
        if f.less_certain {
            " (compressed: less certain)"
        } else {
            ""
        }
    );
    println!("step  read  if full  if video");
    for r in &f.rows {
        println!(
            "{:>4}  {:>4.0}  {:>7.0}  {:>8.0}",
            r.code, r.read, r.if_full, r.if_video
        );
    }
    println!(
        "range {:?}, black {:.0}, white {:.0}, blacks run together {}, whites run together {}, {}",
        f.range,
        f.black,
        f.white,
        f.crushed,
        f.clipped,
        if f.ok() { "intact" } else { "NEEDS ATTENTION" }
    );
}

/// `signal-analyse`: a raw frame file (`--raw` with `--size` and `--format`), or a made-up capture (`--synthetic`).
pub fn analyse(
    raw: Option<&Path>,
    size: &str,
    format: &str,
    synthetic: Option<&str>,
) -> Result<()> {
    let cfg = signal::config()?;
    let (w, h) = size
        .split_once('x')
        .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
        .context("give the size like 1920x1080")?;
    let frame: Frame = match (raw, synthetic) {
        (Some(p), _) => {
            let bytes = std::fs::read(p).with_context(|| format!("cannot read {}", p.display()))?;
            Frame {
                y: signal::luma(&bytes, format, w, h)?,
                width: w,
                height: h,
                format: format.to_string(),
                fps: None,
            }
        }
        (None, Some(kind)) => {
            let v = &cfg.verdict;
            let scale = (v.video_white - v.video_black) / (v.full_white - v.full_black);
            match kind {
                "video" => signal::synthetic(&cfg, w, h, |c| {
                    (v.video_black + f64::from(c) * scale).round() as u8
                }),
                "full" => signal::synthetic(&cfg, w, h, |c| c as u8),
                // A full-range picture taken as if it were video range: everything below 16 and above 235 is cut.
                "cut" => signal::synthetic(&cfg, w, h, |c| {
                    let t = ((f64::from(c) - v.video_black) / (v.video_white - v.video_black))
                        .clamp(0.0, 1.0);
                    (v.video_black + t * (v.video_white - v.video_black)).round() as u8
                }),
                "lifted" => signal::synthetic(&cfg, w, h, |c| {
                    (v.video_black + f64::from(c) * (v.full_white - v.video_black) / 255.0).round()
                        as u8
                }),
                "flat" => signal::synthetic(&cfg, w, h, |_| 90),
                other => bail!("--synthetic is video, full, cut, lifted or flat, not {other}"),
            }
        }
        _ => bail!("give --raw FILE or --synthetic KIND"),
    };
    print(&signal::analyse(&cfg, &frame));
    Ok(())
}

/// `signal-capture`: open the capture device and read one frame. This is the only command that opens a device.
pub fn capture(device: &str) -> Result<()> {
    let cfg = signal::config()?;
    let t = std::time::Instant::now();
    let f = signal::capture(&cfg, device)?;
    println!("read in {:.1} s", t.elapsed().as_secs_f64());
    print(&signal::analyse(&cfg, &f));
    Ok(())
}
