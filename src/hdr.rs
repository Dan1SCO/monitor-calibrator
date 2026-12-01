//! The HDR extra: a plan of patches for the program's own HDR patch window (`hdr_window.rs`), the readings taken with the
//! colorimeter, and what they say: peak luminance per window size, how the screen follows the PQ curve and where it
//! clips, the black level, the white and the primaries. Also the profile numbers (`mhc2.rs`) and the game console
//! helper. All numbers and words are in `data/hdr.toml` and `data/ui/en.toml`.

use crate::{
    data::read_toml,
    display::Display,
    jobs::{self, Emit, Event, Unit},
    paths,
    progress::Progress,
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

// ---- PQ (SMPTE ST 2084) -------------------------------------------------------------------------------------------

const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 4096.0 * 128.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 4096.0 * 32.0;
const C3: f64 = 2392.0 / 4096.0 * 32.0;

/// Light in cd/m2 for a PQ signal (0 to 1): the ST 2084 EOTF.
pub fn pq_to_nits(code: f64) -> f64 {
    let p = code.clamp(0.0, 1.0).powf(1.0 / M2);
    10_000.0 * ((p - C1).max(0.0) / (C2 - C3 * p)).powf(1.0 / M1)
}

/// The PQ signal (0 to 1) that asks for `nits`.
pub fn nits_to_pq(nits: f64) -> f64 {
    let y = (nits / 10_000.0).clamp(0.0, 1.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

// ---- data ----------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct Meter {
    pub default_max_nits: f64,
    pub min_reliable_nits: f64,
    pub min_patch_mm: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Measure {
    pub sizes_pct: Vec<f64>,
    pub peak_window_pct: f64,
    pub full_frame_pct: f64,
    pub settle_ms: u64,
    pub rest_ms: u64,
    pub tracking_window_pct: f64,
    pub tracking_steps: Vec<f64>,
    pub primary_window_pct: f64,
    pub primary_nits: f64,
    pub peak_code: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Judge {
    pub track_tolerance_pct: f64,
    pub clip_rise_pct: f64,
    pub track_from_nits: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProfileCfg {
    pub target_word: String,
    pub min_nits_when_unreadable: f64,
    pub copyright: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConsoleField {
    pub label_key: String,
    pub source: String,
    pub digits: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Console {
    pub id: String,
    pub label_key: String,
    pub steps_key: String,
    pub fields: Vec<ConsoleField>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub meter: Meter,
    pub measure: Measure,
    pub judge: Judge,
    pub profile: ProfileCfg,
    pub console: Vec<Console>,
}

pub fn config() -> Result<Config> {
    let c: Config = read_toml(&paths::data_dir().join("hdr.toml"))?;
    for need in [c.measure.peak_window_pct, c.measure.full_frame_pct] {
        if !c.measure.sizes_pct.contains(&need) {
            bail!("hdr.toml: window {need} % is not in sizes_pct");
        }
    }
    if c.measure.tracking_steps.len() < 5 {
        bail!("hdr.toml: too few tracking steps");
    }
    Ok(c)
}

// ---- the plan ------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Black,
    Peak,
    Track,
    /// 0 red, 1 green, 2 blue.
    Primary(u8),
}

#[derive(Debug, Clone)]
pub struct PatchSpec {
    pub kind: Kind,
    /// The lit share of the screen's area, in percent.
    pub window_pct: f64,
    /// The PQ signal of each channel.
    pub code: [f64; 3],
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub patches: Vec<PatchSpec>,
    /// The screen the window covers: left, top, width, height in pixels.
    pub rect: (i32, i32, u32, u32),
    pub settle_ms: u64,
    pub rest_ms: u64,
}

pub fn build_plan(cfg: &Config, d: &Display) -> Plan {
    let m = &cfg.measure;
    let grey = |c: f64| [c; 3];
    let mut patches = vec![PatchSpec {
        kind: Kind::Black,
        window_pct: 100.0,
        code: grey(0.0),
    }];
    for &s in &m.sizes_pct {
        patches.push(PatchSpec {
            kind: Kind::Peak,
            window_pct: s,
            code: grey(m.peak_code),
        });
    }
    for &c in &m.tracking_steps {
        patches.push(PatchSpec {
            kind: Kind::Track,
            window_pct: m.tracking_window_pct,
            code: grey(c),
        });
    }
    let pc = nits_to_pq(m.primary_nits);
    for ch in 0..3u8 {
        let mut code = [0.0; 3];
        code[ch as usize] = pc;
        patches.push(PatchSpec {
            kind: Kind::Primary(ch),
            window_pct: m.primary_window_pct,
            code,
        });
    }
    Plan {
        patches,
        rect: (d.x, d.y, d.width, d.height),
        settle_ms: m.settle_ms,
        rest_ms: m.rest_ms,
    }
}

// ---- measuring -----------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Sample {
    pub kind: Kind,
    pub window_pct: f64,
    pub code: [f64; 3],
    pub xyz: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Measured {
    pub samples: Vec<Sample>,
    /// The file name of an HDR profile that was in use during the readings and changes the picture (a matrix or curves
    /// that are not the identity). The readings then describe the screen through that correction.
    pub through: Option<String>,
}

/// The HDR profile Windows uses for this screen now, when it changes colours.
fn correcting_profile(d: &Display) -> Option<String> {
    let path = crate::profile::current_hdr(d).ok().flatten()?;
    let info = crate::mhc2::read_info(&std::fs::read(&path).ok()?).ok()?;
    (!info.is_identity()).then(|| {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn xyz_of(nits: f64, xy: [f64; 2]) -> [f64; 3] {
    if xy[1] <= 0.0 {
        return [0.0, nits, 0.0];
    }
    [
        nits * xy[0] / xy[1],
        nits,
        nits * (1.0 - xy[0] - xy[1]) / xy[1],
    ]
}

/// Show every patch of the plan in the HDR patch window and read it with the colorimeter. The screen must already have
/// HDR on (the program never turns it on). The window is closed when this returns, however it ends.
pub fn measure(unit: &Unit, plan: &Plan, cancel: &AtomicBool, emit: &Emit) -> Result<Measured> {
    // The state now, not the one from when the screens were listed: HDR may have been switched since.
    if !hdr_on_now(&unit.display) {
        bail!("HDR is off on this screen: turn it on in Windows or macOS first, then measure");
    }
    let window = crate::hdr_window::PatchWindow::open(plan.rect)?;
    let mut out = Measured {
        through: correcting_profile(&unit.display),
        ..Measured::default()
    };
    let total = plan.patches.len();
    for (i, p) in plan.patches.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) || window.aborted() {
            bail!("stopped");
        }
        emit(Event::Progress {
            idx: unit.idx,
            progress: Progress {
                stage: "stage_hdr".into(),
                readings: i as u32,
                fraction: i as f32 / total as f32,
                note: String::new(),
            },
        });
        window.show(p.window_pct / 100.0, p.code)?;
        std::thread::sleep(Duration::from_millis(plan.settle_ms));
        let r = jobs::read_spot(unit.instrument, &unit.ccss, &unit.observer, cancel)?;
        out.samples.push(Sample {
            kind: p.kind,
            window_pct: p.window_pct,
            code: p.code,
            xyz: xyz_of(r.nits, r.xy),
        });
        // A black rest, so a bright patch does not dim or heat the next one.
        window.show(0.0, [0.0; 3])?;
        std::thread::sleep(Duration::from_millis(plan.rest_ms));
    }
    window.close();
    Ok(out)
}

// ---- what the readings say -----------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TrackPoint {
    pub code: f64,
    pub target_nits: f64,
    pub nits: f64,
    /// Percent above (+) or below (-) the target.
    pub error_pct: f64,
}

/// A line of text for the person: a key in `data/ui/en.toml` and its fill-ins.
#[derive(Debug, Clone)]
pub struct Note {
    pub key: String,
    pub args: Vec<(String, String)>,
}

fn note(key: &str, args: &[(&str, String)]) -> Note {
    Note {
        key: key.into(),
        args: args
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Analysis {
    /// The correcting HDR profile that was on during the readings (see [`Measured::through`]).
    pub through: Option<String>,
    /// Peak luminance per window size: (percent of the screen, cd/m2).
    pub peaks: Vec<(f64, f64)>,
    /// The peak on the window `peak_window_pct`, and the full-frame white.
    pub peak_nits: f64,
    pub full_frame_nits: f64,
    /// The black patch, None when it is below what the colorimeter reads.
    pub black_nits: Option<f64>,
    pub tracking: Vec<TrackPoint>,
    /// The signal and light at which the curve stops rising (the clip point), when it does.
    pub clip: Option<(f64, f64)>,
    /// The first step that falls short of the curve by more than the tolerance.
    pub rolloff_code: Option<f64>,
    pub white_xy: Option<[f64; 2]>,
    pub primaries_xy: Option<[[f64; 2]; 3]>,
    pub notes: Vec<Note>,
}

fn xy_of(xyz: [f64; 3]) -> [f64; 2] {
    let s = xyz[0] + xyz[1] + xyz[2];
    if s <= 0.0 {
        [0.0, 0.0]
    } else {
        [xyz[0] / s, xyz[1] / s]
    }
}

pub fn analyse(
    cfg: &Config,
    m: &Measured,
    edid: Option<&crate::edid::Edid>,
    meter_max: Option<f64>,
) -> Result<Analysis> {
    let (c, j) = (&cfg.measure, &cfg.judge);
    let mut a = Analysis::default();
    let max_nits = meter_max.unwrap_or(cfg.meter.default_max_nits);
    for s in m.samples.iter().filter(|s| s.kind == Kind::Peak) {
        a.peaks.push((s.window_pct, s.xyz[1]));
    }
    a.peaks.sort_by(|x, y| x.0.total_cmp(&y.0));
    a.peak_nits = a
        .peaks
        .iter()
        .find(|p| p.0 == c.peak_window_pct)
        .map(|p| p.1)
        .context("no reading of the peak window")?;
    a.full_frame_nits = a
        .peaks
        .iter()
        .find(|p| p.0 == c.full_frame_pct)
        .map(|p| p.1)
        .context("no reading of the full-frame window")?;
    let white = m
        .samples
        .iter()
        .find(|s| s.kind == Kind::Peak && s.window_pct == c.peak_window_pct)
        .map(|s| s.xyz);
    a.white_xy = white.map(xy_of);
    if let Some(b) = m.samples.iter().find(|s| s.kind == Kind::Black) {
        let y = b.xyz[1];
        if y >= cfg.meter.min_reliable_nits {
            a.black_nits = Some(y);
        } else {
            a.notes.push(note(
                "hdr_note_black_low",
                &[("limit", format!("{}", cfg.meter.min_reliable_nits))],
            ));
        }
    }
    // PQ tracking.
    let mut rows: Vec<&Sample> = m.samples.iter().filter(|s| s.kind == Kind::Track).collect();
    rows.sort_by(|x, y| x.code[0].total_cmp(&y.code[0]));
    for s in &rows {
        let target = pq_to_nits(s.code[0]);
        let nits = s.xyz[1];
        a.tracking.push(TrackPoint {
            code: s.code[0],
            target_nits: target,
            nits,
            error_pct: if target > 0.0 {
                (nits / target - 1.0) * 100.0
            } else {
                0.0
            },
        });
    }
    a.rolloff_code = a
        .tracking
        .iter()
        .find(|t| t.target_nits >= j.track_from_nits && t.error_pct < -j.track_tolerance_pct)
        .map(|t| t.code);
    // The clip point: from some step up, more signal gives no more light.
    let mut clip = None;
    for i in 1..a.tracking.len() {
        let rest_flat = (i..a.tracking.len()).all(|k| {
            let prev = a.tracking[k - 1].nits;
            prev > 0.0 && a.tracking[k].nits <= prev * (1.0 + j.clip_rise_pct / 100.0)
        });
        if rest_flat && a.tracking[i - 1].nits > j.track_from_nits {
            clip = Some((a.tracking[i - 1].code, a.tracking[i - 1].nits));
            break;
        }
    }
    a.clip = clip;
    // Primaries (each read at the same brightness on its own).
    let prim: Vec<[f64; 2]> = (0..3u8)
        .filter_map(|ch| {
            m.samples
                .iter()
                .find(|s| s.kind == Kind::Primary(ch))
                .map(|s| xy_of(s.xyz))
        })
        .collect();
    if prim.len() == 3 {
        a.primaries_xy = Some([prim[0], prim[1], prim[2]]);
    }
    // Warnings.
    a.through.clone_from(&m.through);
    if let Some(p) = &m.through {
        a.notes
            .push(note("hdr_note_through", &[("name", p.clone())]));
    }
    let top = m.samples.iter().map(|s| s.xyz[1]).fold(0.0, f64::max);
    if top > max_nits * 0.95 {
        a.notes.push(note(
            "hdr_note_over_meter",
            &[
                ("nits", format!("{top:.0}")),
                ("max", format!("{max_nits:.0}")),
            ],
        ));
    }
    if let Some(e) = edid {
        let (w, h) = (e.width_cm as f64 * 10.0, e.height_cm as f64 * 10.0);
        let small = c.sizes_pct.iter().copied().fold(f64::MAX, f64::min);
        let short = w.min(h) * (small / 100.0).sqrt();
        if h > 0.0 && short < cfg.meter.min_patch_mm {
            a.notes.push(note(
                "hdr_note_small_patch",
                &[("pct", format!("{small}")), ("mm", format!("{short:.0}"))],
            ));
        }
    }
    if a.peaks.len() >= 2 {
        let (first, last) = (a.peaks[0].1, a.peaks[a.peaks.len() - 1].1);
        if first > 0.0 && last / first < 0.8 {
            a.notes.push(note(
                "hdr_note_limiter",
                &[
                    ("small", format!("{first:.0}")),
                    ("full", format!("{last:.0}")),
                ],
            ));
        }
    }
    Ok(a)
}

// ---- the game console helper ---------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ConsoleHelp {
    pub label_key: String,
    pub steps_key: String,
    /// (label key, the number as text).
    pub rows: Vec<(String, String)>,
}

pub fn console_help(cfg: &Config, a: &Analysis, min_nits_floor: f64) -> Vec<ConsoleHelp> {
    cfg.console
        .iter()
        .map(|c| ConsoleHelp {
            label_key: c.label_key.clone(),
            steps_key: c.steps_key.clone(),
            rows: c
                .fields
                .iter()
                .map(|f| {
                    let v = match f.source.as_str() {
                        "min_nits" => a.black_nits.unwrap_or(min_nits_floor),
                        "peak_nits" => a.peak_nits,
                        "full_frame_nits" => a.full_frame_nits,
                        _ => 0.0,
                    };
                    (f.label_key.clone(), format!("{v:.*}", f.digits))
                })
                .collect(),
        })
        .collect()
}

/// HDR is on for this screen now. While it is, many monitors lock their own settings menu and the SDR loops read the
/// wrong thing, so the kit makes no monitor change on it.
pub fn hdr_on(d: &Display) -> bool {
    d.hdr.as_ref().is_some_and(|h| h.enabled)
}

/// [`hdr_on`] read from the system now (the screen is found again by its system name), falling back to the saved state
/// when the list cannot be read. A person may switch HDR between detecting the screens and measuring.
pub fn hdr_on_now(d: &Display) -> bool {
    crate::display::list()
        .ok()
        .and_then(|l| l.into_iter().find(|x| x.gdi_name == d.gdi_name))
        .map_or_else(|| hdr_on(d), |x| hdr_on(&x))
}
