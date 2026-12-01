//! Fine-tune by eye (`data/finetune.toml`): two patches, 90% white and 50% grey, shown side by side on two screens at the
//! same luminance, and a two-dimensional nudge of this screen's white in u'v'. The nudge is applied with the monitor's
//! own gains or a new calibration, the white is measured again, and the result is kept as that screen's target for the
//! observer and correction file it was measured with (a different observer or correction does not use it).

use crate::{
    data::read_toml,
    naming::DisplayDirs,
    paths,
    solve::{inv3, uv_from_xy},
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Deserialize)]
pub struct Patch {
    pub white_level: f64,
    pub grey_level: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pad {
    pub half: f64,
    pub extended_half: f64,
    pub step: f64,
    pub ignore_below: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Apply {
    pub gains_max_duv: f64,
    pub second_viewer: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rules {
    pub patch: Patch,
    pub pad: Pad,
    pub apply: Apply,
}

pub fn rules() -> Result<Rules> {
    read_toml(&paths::data_dir().join("finetune.toml"))
}

/// A nudge of the white in u'v'.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Nudge {
    pub du: f64,
    pub dv: f64,
}

impl Nudge {
    pub fn len(&self) -> f64 {
        self.du.hypot(self.dv)
    }

    pub fn is_zero(&self) -> bool {
        self.du == 0.0 && self.dv == 0.0
    }

    /// Move by `n` steps along each axis, kept inside the box of half-width `half`. Rounded to the step so repeated
    /// steps do not drift.
    pub fn stepped(self, pad: &Pad, half: f64, n_u: i32, n_v: i32) -> Nudge {
        let snap = |v: f64| (v / pad.step).round() * pad.step;
        Nudge {
            du: snap((self.du + f64::from(n_u) * pad.step).clamp(-half, half)),
            dv: snap((self.dv + f64::from(n_v) * pad.step).clamp(-half, half)),
        }
    }

    /// Set from a point of the box (each axis -1 to 1 of the half-width), snapped to the step.
    pub fn from_box(pad: &Pad, half: f64, fu: f64, fv: f64) -> Nudge {
        let snap = |v: f64| (v / pad.step).round() * pad.step;
        Nudge {
            du: snap(fu.clamp(-1.0, 1.0) * half),
            dv: snap(fv.clamp(-1.0, 1.0) * half),
        }
    }
}

/// The average of what each viewer chose.
pub fn mean(viewers: &[Nudge]) -> Nudge {
    if viewers.is_empty() {
        return Nudge::default();
    }
    let n = viewers.len() as f64;
    Nudge {
        du: viewers.iter().map(|v| v.du).sum::<f64>() / n,
        dv: viewers.iter().map(|v| v.dv).sum::<f64>() / n,
    }
}

/// xy of a u'v' chromaticity.
pub fn uv_to_xy(uv: [f64; 2]) -> [f64; 2] {
    let d = 6.0 * uv[0] - 16.0 * uv[1] + 12.0;
    [9.0 * uv[0] / d, 4.0 * uv[1] / d]
}

/// The white to aim for: the current goal moved by the nudge.
pub fn target_xy(goal_xy: [f64; 2], n: Nudge) -> [f64; 2] {
    let uv = uv_from_xy(goal_xy);
    uv_to_xy([uv[0] + n.du, uv[1] + n.dv])
}

/// How a nudge is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Too small to repeat: nothing is changed.
    Ignore,
    /// The monitor's own colour gains, then measure the white again.
    Gains,
    /// A new calibration to the new white.
    Recalibrate,
}

pub fn route(r: &Rules, n: Nudge, has_gains: bool) -> Route {
    if n.len() < r.pad.ignore_below {
        Route::Ignore
    } else if has_gains && n.len() <= r.apply.gains_max_duv {
        Route::Gains
    } else {
        Route::Recalibrate
    }
}

/// The grey code (0 to 1) each of two screens is driven with so that both give the same luminance at `level`
/// (0 to 1 of the stimulus on the screen that is dimmer). Each screen is (white cd/m2, gamma).
pub fn matched_codes(level: f64, a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let y = (a.0 * level.powf(a.1)).min(b.0 * level.powf(b.1));
    let code = |s: (f64, f64)| {
        if s.0 > 0.0 && s.1 > 0.0 {
            (y / s.0).powf(1.0 / s.1).clamp(0.0, 1.0)
        } else {
            level
        }
    };
    (code(a), code(b))
}

/// Linear mix of the three primaries that gives white `xy` (Y = 1 in total), from the primaries' chromaticities.
fn mix_for(prim: [[f64; 2]; 3], xy: [f64; 2]) -> Option<[f64; 3]> {
    let col = |p: [f64; 2]| [p[0] / p[1], 1.0, (1.0 - p[0] - p[1]) / p[1]];
    let (r, g, b) = (col(prim[0]), col(prim[1]), col(prim[2]));
    let inv = inv3([r[0], g[0], b[0], r[1], g[1], b[1], r[2], g[2], b[2]]);
    let w = [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]];
    let s = [0, 1, 2].map(|i| inv[3 * i] * w[0] + inv[3 * i + 1] * w[1] + inv[3 * i + 2] * w[2]);
    s.iter().all(|v| v.is_finite() && *v > 0.0).then_some(s)
}

/// What to draw on the screen being tuned so a grey of code `code` (0 to 1, at the screen's gamma `gamma`) shows
/// white moved from `base_xy` to `new_xy`, with the same luminance (scaled down together if a channel would clip).
/// Without the primaries the grey is returned unchanged.
pub fn preview_rgb(
    code: f64,
    gamma: f64,
    primaries: Option<[[f64; 2]; 3]>,
    base_xy: [f64; 2],
    new_xy: [f64; 2],
) -> [u8; 3] {
    let grey = (code.clamp(0.0, 1.0) * 255.0).round() as u8;
    let Some(p) = primaries else {
        return [grey; 3];
    };
    let (Some(base), Some(new)) = (mix_for(p, base_xy), mix_for(p, new_xy)) else {
        return [grey; 3];
    };
    let (sb, sn): (f64, f64) = (base.iter().sum(), new.iter().sum());
    let lin = code.powf(gamma);
    let mut v = [0.0; 3];
    for i in 0..3 {
        v[i] = lin * (new[i] / sn) / (base[i] / sb);
    }
    let top = v.iter().copied().fold(0.0, f64::max);
    let k = if top > 1.0 { 1.0 / top } else { 1.0 };
    v.map(|c| ((c * k).clamp(0.0, 1.0).powf(1.0 / gamma) * 255.0).round() as u8)
}

// ---- the stored target ---------------------------------------------------------------------------------------------

/// A screen's own target white, found by eye, for one observer and correction file (and one pair of screens: a
/// reference's name, or empty for the standard white).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stored {
    pub observer: String,
    pub correction: String,
    #[serde(default)]
    pub pair: String,
    pub white_xy: [f64; 2],
    /// What each viewer chose, as u'v' nudges.
    #[serde(default)]
    pub viewers: Vec<Nudge>,
    pub date: String,
}

fn file(dirs: &DisplayDirs) -> std::path::PathBuf {
    dirs.root.join("Targets.json")
}

pub fn load(dirs: &DisplayDirs) -> Vec<Stored> {
    fs::read_to_string(file(dirs))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// The target kept for this observer, correction and pair, if any.
pub fn lookup<'a>(
    all: &'a [Stored],
    observer: &str,
    correction: &str,
    pair: &str,
) -> Option<&'a Stored> {
    all.iter()
        .find(|s| s.observer == observer && s.correction == correction && s.pair == pair)
}

/// Keep a target, replacing the one with the same observer, correction and pair.
pub fn store(dirs: &DisplayDirs, s: Stored) -> Result<()> {
    let mut all = load(dirs);
    all.retain(|o| !(o.observer == s.observer && o.correction == s.correction && o.pair == s.pair));
    all.push(s);
    fs::create_dir_all(&dirs.root)?;
    let f = file(dirs);
    fs::write(&f, serde_json::to_string_pretty(&all)?)
        .with_context(|| format!("cannot write {}", f.display()))
}
