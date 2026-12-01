//! White-point gain solve, ported from `reference/calibration/cal-lib.ps1` (Get-WhiteSolve).

use crate::ti3::Ti3;
use anyhow::{Context, Result};

/// CIE 1976 u'v' of D65.
pub const D65_UV: [f64; 2] = [0.1978, 0.4683];
pub const D65_XY: [f64; 2] = [0.3127, 0.3290];

pub fn xy(xyz: [f64; 3]) -> [f64; 2] {
    let s = xyz[0] + xyz[1] + xyz[2];
    [xyz[0] / s, xyz[1] / s]
}

pub fn uv(xyz: [f64; 3]) -> [f64; 2] {
    let d = xyz[0] + 15.0 * xyz[1] + 3.0 * xyz[2];
    [4.0 * xyz[0] / d, 9.0 * xyz[1] / d]
}

/// Distance in u'v' between a white and D65.
pub fn duv_from_d65(xyz: [f64; 3]) -> f64 {
    let c = uv(xyz);
    ((c[0] - D65_UV[0]).powi(2) + (c[1] - D65_UV[1]).powi(2)).sqrt()
}

/// McCamy's correlated colour temperature from xy.
pub fn cct(xy: [f64; 2]) -> f64 {
    let n = (xy[0] - 0.3320) / (0.1858 - xy[1]);
    449.0 * n.powi(3) + 3525.0 * n * n + 6823.3 * n + 5520.33
}

pub fn inv3(a: [f64; 9]) -> [f64; 9] {
    let det = a[0] * (a[4] * a[8] - a[5] * a[7]) - a[1] * (a[3] * a[8] - a[5] * a[6])
        + a[2] * (a[3] * a[7] - a[4] * a[6]);
    [
        (a[4] * a[8] - a[5] * a[7]) / det,
        (a[2] * a[7] - a[1] * a[8]) / det,
        (a[1] * a[5] - a[2] * a[4]) / det,
        (a[5] * a[6] - a[3] * a[8]) / det,
        (a[0] * a[8] - a[2] * a[6]) / det,
        (a[2] * a[3] - a[0] * a[5]) / det,
        (a[3] * a[7] - a[4] * a[6]) / det,
        (a[1] * a[6] - a[0] * a[7]) / det,
        (a[0] * a[4] - a[1] * a[3]) / det,
    ]
}

#[derive(Debug, Clone)]
pub struct WhiteSolve {
    /// White luminance, cd/m2.
    pub lum: f64,
    pub x: f64,
    pub y: f64,
    /// u'v' distance from D65.
    pub duv: f64,
    /// Average gamma over the 10..90 % greys.
    pub gamma: f64,
    /// Next RGB gains (percent, 0..100).
    pub next: [i32; 3],
    /// How much of each colour the goal white needs, as a share of what the measured white has now (1 = right).
    pub scale: [f64; 3],
}

/// Summary and next gains for one measured mode. `gains` are the current gains (percent).
/// `ref_m` is a measurement from an additive mode, whose primaries stand in for modes that remap colour,
/// where R+G+B no longer adds up to white (scaled to this mode's white level).
pub fn white_solve(
    m: &Ti3,
    gains: [f64; 3],
    gain_exp: f64,
    ref_m: Option<&Ti3>,
) -> Result<WhiteSolve> {
    white_solve_to(m, gains, gain_exp, ref_m, D65_XY, [100.0; 3])
}

/// u'v' of a chromaticity.
pub fn uv_from_xy(xy: [f64; 2]) -> [f64; 2] {
    let d = -2.0 * xy[0] + 12.0 * xy[1] + 3.0;
    [4.0 * xy[0] / d, 9.0 * xy[1] / d]
}

/// Distance in u'v' between two whites.
pub fn uv_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// [`white_solve`] aimed at any white: D65 for a standard target, the trusted screen's white when matching.
/// D65 uses the constants of `cal-lib.ps1`, so the standard path stays identical to the seed script. `limits` are the
/// highest gains (percent) each channel may be given.
pub fn white_solve_to(
    m: &Ti3,
    gains: [f64; 3],
    gain_exp: f64,
    ref_m: Option<&Ti3>,
    goal_xy: [f64; 2],
    limits: [f64; 3],
) -> Result<WhiteSolve> {
    white_solve_with(m, gains, [gain_exp; 3], ref_m, goal_xy, limits)
}

/// How strongly a gain control acts, learned from one move: the gain went from `before` to `after` (percent) and
/// the share of that colour the white still needs went from `need_before` to `need_after` (the `scale` of two
/// solves). The answer is the exponent of "light = gain ^ exponent"; None when the gain did not move enough to tell.
/// Kept inside 0.15 to 4, so one odd reading cannot send the next move far out.
pub fn learned_exponent(before: f64, after: f64, need_before: f64, need_after: f64) -> Option<f64> {
    if before <= 0.0 || after <= 0.0 || need_before <= 0.0 || need_after <= 0.0 {
        return None;
    }
    let moved = (after / before).ln();
    if moved.abs() < 0.02 {
        return None;
    }
    let got = (need_before / need_after).ln();
    let e = got / moved;
    e.is_finite().then(|| e.clamp(0.15, 4.0))
}

/// [`white_solve_to`] with one exponent per channel, for a loop that learns each gain's strength as it goes.
pub fn white_solve_with(
    m: &Ti3,
    gains: [f64; 3],
    gain_exp: [f64; 3],
    ref_m: Option<&Ti3>,
    goal_xy: [f64; 2],
    limits: [f64; 3],
) -> Result<WhiteSolve> {
    let need = |t: &Ti3, r, g, b| {
        t.find(r, g, b)
            .map(|p| p.xyz)
            .with_context(|| format!("patch {r},{g},{b} missing"))
    };
    let w = need(m, 100.0, 100.0, 100.0)?;
    let k = need(m, 0.0, 0.0, 0.0)?;
    let keys = [(100.0, 0.0, 0.0), (0.0, 100.0, 0.0), (0.0, 0.0, 100.0)];
    let mut p = [[0.0; 3]; 3];
    for (i, (r, g, b)) in keys.into_iter().enumerate() {
        p[i] = match ref_m {
            Some(rm) => {
                let f = w[1] / need(rm, 100.0, 100.0, 100.0)?[1];
                let q = need(rm, r, g, b)?;
                [q[0] * f, q[1] * f, q[2] * f]
            }
            None => need(m, r, g, b)?,
        };
    }
    let [x, y] = xy(w);
    let mut gs = Vec::new();
    for q in [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0] {
        let r = need(m, q, q, q)?;
        gs.push(((r[1] - k[1]) / (w[1] - k[1])).ln() / (q / 100.0).ln());
    }
    let inv = inv3([
        p[0][0], p[1][0], p[2][0], p[0][1], p[1][1], p[2][1], p[0][2], p[1][2], p[2][2],
    ]);
    // Channel scale = (primaries' mix for D65) / (primaries' mix for the measured white): driven by the white error,
    // so the primaries not adding up exactly to white (correction-file and measurement error) cancels out.
    let tgt = if goal_xy == D65_XY {
        [0.95047 * w[1], w[1], 1.08883 * w[1]]
    } else {
        [
            goal_xy[0] / goal_xy[1] * w[1],
            w[1],
            (1.0 - goal_xy[0] - goal_xy[1]) / goal_xy[1] * w[1],
        ]
    };
    let mut cand = [0.0; 3];
    let mut scale = [1.0; 3];
    for r in 0..3 {
        let num = inv[3 * r] * tgt[0] + inv[3 * r + 1] * tgt[1] + inv[3 * r + 2] * tgt[2];
        let den = inv[3 * r] * w[0] + inv[3 * r + 1] * w[1] + inv[3 * r + 2] * w[2];
        scale[r] = (num / den).max(0.01);
        cand[r] = gains[r] * scale[r].powf(1.0 / gain_exp[r].max(0.05));
    }
    // Scale all three down together when any would go over its ceiling, so the colour balance is kept.
    let sc = cand
        .iter()
        .zip(limits)
        .map(|(c, l)| l / c)
        .fold(1.0, f64::min);
    let next = [0, 1, 2].map(|i| (cand[i] * sc).round().clamp(0.0, limits[i].floor()) as i32);
    Ok(WhiteSolve {
        lum: w[1],
        x,
        y,
        duv: duv_from_d65(w),
        gamma: gs.iter().sum::<f64>() / gs.len() as f64,
        next,
        scale,
    })
}

#[cfg(test)]
mod tests {
    use super::learned_exponent;

    /// A gain halved that took a quarter of the colour away: light = gain squared.
    #[test]
    fn learns_a_square_law() {
        let e = learned_exponent(50.0, 25.0, 0.25, 1.0).unwrap();
        assert!((e - 2.0).abs() < 1e-9, "{e}");
    }

    /// The first run on a Samsung G93SC: blue cut from 50 to 23 moved the white about a fifth of the way a square
    /// law promised. The exponent learned is well under 1, so the next cut is much deeper.
    #[test]
    fn learns_a_weak_gain() {
        // The white needed 0.60 of its blue; after the cut it still needed 0.80 of what was left.
        let e = learned_exponent(50.0, 23.0, 0.60, 0.80).unwrap();
        assert!(e > 0.3 && e < 0.5, "{e}");
    }

    /// A gain that did not move tells nothing, and a wild reading stays inside the limits.
    #[test]
    fn stays_safe() {
        assert!(learned_exponent(50.0, 50.0, 0.9, 0.95).is_none());
        assert!(learned_exponent(0.0, 20.0, 0.9, 0.95).is_none());
        assert_eq!(learned_exponent(50.0, 49.0, 0.5, 1.0).unwrap(), 4.0);
        assert_eq!(learned_exponent(50.0, 10.0, 0.99, 1.0).unwrap(), 0.15);
    }
}
