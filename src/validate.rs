//! PASS or FAIL for a finished screen, and the colorimeter self-check, with the limits in `data/validation.toml`.
//!
//! The tone curve is judged against the target's own curve at every grey step, in CIE lightness (L*), not against one
//! gamma number: a BT.1886 target on a screen whose black is not zero is a different curve at the dark steps than a
//! power curve of the same exponent, and comparing the two would fail every LCD.

use crate::{
    analyse::Analysis,
    argyll::Curve,
    data::read_toml,
    paths,
    references::Reference,
    solve::{uv_distance, uv_from_xy},
};
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct Limits {
    white: WhiteLimit,
    brightness: BrightLimit,
    tone: ToneLimit,
    range: RangeLimit,
    selfcheck: SelfCheckLimit,
}

#[derive(Debug, Clone, Deserialize)]
struct WhiteLimit {
    max_duv: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct BrightLimit {
    max_pct: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct ToneLimit {
    from_pct: f64,
    max_avg_lstar: f64,
    max_worst_lstar: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct RangeLimit {
    min_share_of_reference: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct SelfCheckLimit {
    max_duv: f64,
    max_nits_pct: f64,
}

pub fn limits() -> Result<Limits> {
    read_toml(&paths::data_dir().join("validation.toml"))
}

/// One line of the verdict: what was checked, the value, its limit, and whether it passed. `id` is the text key suffix
/// (`check_<id>`); the numbers go into the sentence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub value: f64,
    pub limit: f64,
    pub pass: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Validation {
    pub pass: bool,
    pub checks: Vec<Check>,
}

/// What the screen was aimed at.
pub struct Aim<'a> {
    pub white_xy: [f64; 2],
    pub curve: &'a Curve,
    /// The brightness goal; None when the screen's own brightness was kept.
    pub nits: Option<f64>,
    /// False when the readings were made with an observer whose brightness is not photometric.
    pub photometric: bool,
    /// The reference's colour range (percent of sRGB), when the screen was matched to one.
    pub reference_range: Option<f64>,
}

fn srgb_eotf(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Expected luminance at grey step `p` (0 to 1) as a share of the way from black to white, for this curve.
pub fn expected_relative(curve: &Curve, p: f64, white: f64, black: f64) -> f64 {
    match curve {
        Curve::Power(g) => p.powf(*g),
        Curve::Srgb => srgb_eotf(p),
        Curve::Bt1886(g) => {
            if black <= 0.0 || white <= black {
                return p.powf(*g);
            }
            let (lw, lb) = (white.powf(1.0 / g), black.powf(1.0 / g));
            let a = (lw - lb).powf(*g);
            let b = lb / (lw - lb);
            ((a * (p + b).max(0.0).powf(*g)) - black) / (white - black)
        }
    }
}

fn lstar(y: f64) -> f64 {
    if y > 0.008856 {
        116.0 * y.cbrt() - 16.0
    } else {
        903.3 * y
    }
}

/// (average, worst) lightness error over the measured grey steps from `from_pct` to 90.
pub fn tone_errors(a: &Analysis, curve: &Curve, from_pct: f64) -> Option<(f64, f64)> {
    let (yw, yk) = (a.white_nits, a.black_nits);
    if yw <= 0.0 {
        return None;
    }
    let errs: Vec<f64> = a
        .gamma_steps
        .iter()
        .filter(|(p, g)| *p >= from_pct && g.is_finite())
        .map(|(p, g)| {
            let rel_measured = (p / 100.0).powf(*g);
            let rel_expected = expected_relative(curve, p / 100.0, yw, yk);
            let y_m = (yk + (yw - yk) * rel_measured) / yw;
            let y_e = (yk + (yw - yk) * rel_expected) / yw;
            (lstar(y_m) - lstar(y_e)).abs()
        })
        .collect();
    if errs.is_empty() {
        return None;
    }
    let avg = errs.iter().sum::<f64>() / errs.len() as f64;
    let worst = errs.iter().copied().fold(0.0, f64::max);
    Some((avg, worst))
}

/// The tone error as a gamma difference, for the verdict bands of `pipeline.toml`: the average gap between the gamma
/// each grey step measured and the gamma the target curve would give at that step (20 to 90 percent).
pub fn gamma_error(a: &Analysis, curve: &Curve) -> f64 {
    let (yw, yk) = (a.white_nits, a.black_nits);
    let gaps: Vec<f64> = a
        .gamma_steps
        .iter()
        .filter(|(p, g)| *p >= 20.0 && g.is_finite())
        .filter_map(|(p, g)| {
            let rel = expected_relative(curve, p / 100.0, yw, yk);
            (rel > 0.0).then(|| (g - rel.ln() / (p / 100.0).ln()).abs())
        })
        .collect();
    if gaps.is_empty() {
        f64::NAN
    } else {
        gaps.iter().sum::<f64>() / gaps.len() as f64
    }
}

/// PASS or FAIL for a finished screen.
pub fn validate(l: &Limits, a: &Analysis, aim: &Aim) -> Validation {
    let mut checks = vec![];
    let duv = uv_distance(a.white_uv, uv_from_xy(aim.white_xy));
    checks.push(Check {
        id: "white".into(),
        value: duv,
        limit: l.white.max_duv,
        pass: duv <= l.white.max_duv,
    });
    if let Some(goal) = aim.nits
        && aim.photometric
        && goal > 0.0
    {
        let pct = (a.white_nits - goal).abs() / goal * 100.0;
        checks.push(Check {
            id: "brightness".into(),
            value: pct,
            limit: l.brightness.max_pct,
            pass: pct <= l.brightness.max_pct,
        });
    }
    if let Some((avg, worst)) = tone_errors(a, aim.curve, l.tone.from_pct) {
        checks.push(Check {
            id: "tone_avg".into(),
            value: avg,
            limit: l.tone.max_avg_lstar,
            pass: avg <= l.tone.max_avg_lstar,
        });
        checks.push(Check {
            id: "tone_worst".into(),
            value: worst,
            limit: l.tone.max_worst_lstar,
            pass: worst <= l.tone.max_worst_lstar,
        });
    }
    if let (Some(r), Some(d)) = (aim.reference_range, a.srgb_area_pct)
        && r > 0.0
    {
        let share = d / r;
        checks.push(Check {
            id: "range".into(),
            value: share,
            limit: l.range.min_share_of_reference,
            pass: share >= l.range.min_share_of_reference,
        });
    }
    Validation {
        pass: checks.iter().all(|c| c.pass),
        checks,
    }
}

/// The colorimeter self-check: the screen the reference was measured on, read again now against the saved reference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfCheck {
    pub pass: bool,
    pub duv: f64,
    pub nits_pct: f64,
    pub max_duv: f64,
    pub max_nits_pct: f64,
}

pub fn self_check(l: &Limits, r: &Reference, xy: [f64; 2], nits: f64) -> SelfCheck {
    let duv = uv_distance(uv_from_xy(xy), uv_from_xy(r.white_xy));
    let pct = if r.nits > 0.0 {
        (nits - r.nits).abs() / r.nits * 100.0
    } else {
        0.0
    };
    SelfCheck {
        pass: duv <= l.selfcheck.max_duv && pct <= l.selfcheck.max_nits_pct,
        duv,
        nits_pct: pct,
        max_duv: l.selfcheck.max_duv,
        max_nits_pct: l.selfcheck.max_nits_pct,
    }
}
