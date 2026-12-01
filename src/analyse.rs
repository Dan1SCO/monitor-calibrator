//! Verification analysis of one dispread measurement: white, black, contrast, gamma per step, gamut.
//! Ported from `reference/calibration/analyse.ps1` (the colverify part is not ported: it needs a reference file).

use crate::{
    solve::{cct, duv_from_d65, uv, xy},
    ti3::Ti3,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub white_nits: f64,
    pub white_xy: [f64; 2],
    /// u'v' of the white, for the white-target picture.
    pub white_uv: [f64; 2],
    pub cct_k: f64,
    /// u'v' distance from D65.
    pub duv: f64,
    pub black_nits: f64,
    /// White over black, None for a true zero black (OLED).
    pub contrast: Option<f64>,
    /// (grey percent, gamma) for each measured step from 10 to 90.
    pub gamma_steps: Vec<(f64, f64)>,
    pub gamma_avg: f64,
    /// Measured red, green, blue xy, when the primaries were measured.
    pub primaries: Option<[[f64; 2]; 3]>,
    /// Triangle area of the measured primaries over the sRGB triangle, in percent.
    pub srgb_area_pct: Option<f64>,
    /// Every patch as read (absolute XYZ): the colour accuracy of the report is worked out from these.
    #[serde(default)]
    pub patches: Vec<crate::ti3::Patch>,
}

fn tri_area(p: [[f64; 2]; 3]) -> f64 {
    ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs()
        / 2.0
}

pub const SRGB_PRIMARIES: [[f64; 2]; 3] = [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]];

pub fn analyse(t: &Ti3) -> Result<Analysis> {
    let w = t.find(100.0, 100.0, 100.0).context("no white patch")?.xyz;
    let k = t.find(0.0, 0.0, 0.0).context("no black patch")?.xyz;
    let white_xy = xy(w);
    let gamma_steps: Vec<(f64, f64)> = (1..=9)
        .filter_map(|i| {
            let p = f64::from(i) * 10.0;
            let r = t.grey(p)?.xyz;
            Some((p, ((r[1] - k[1]) / (w[1] - k[1])).ln() / (p / 100.0).ln()))
        })
        .collect();
    let gamma_avg = if gamma_steps.is_empty() {
        f64::NAN
    } else {
        gamma_steps.iter().map(|s| s.1).sum::<f64>() / gamma_steps.len() as f64
    };
    let prim = [(100.0, 0.0, 0.0), (0.0, 100.0, 0.0), (0.0, 0.0, 100.0)]
        .map(|(r, g, b)| t.find(r, g, b).map(|p| xy(p.xyz)));
    let primaries = match prim {
        [Some(r), Some(g), Some(b)] => Some([r, g, b]),
        _ => None,
    };
    Ok(Analysis {
        white_nits: w[1],
        white_xy,
        white_uv: uv(w),
        cct_k: cct(white_xy),
        duv: duv_from_d65(w),
        black_nits: k[1],
        contrast: (k[1] > 0.0005).then(|| w[1] / k[1]),
        gamma_steps,
        gamma_avg,
        primaries,
        srgb_area_pct: primaries.map(|p| 100.0 * tri_area(p) / tri_area(SRGB_PRIMARIES)),
        patches: t.patches.clone(),
    })
}

impl Analysis {
    /// One plain line, as analyse.ps1 prints it.
    pub fn summary(&self) -> String {
        format!(
            "white {:.1} cd/m2  xy {:.4},{:.4}  CCT {:.0} K  du'v' from D65 {:.4}  black {:.3} cd/m2  gamma avg {:.2}",
            self.white_nits,
            self.white_xy[0],
            self.white_xy[1],
            self.cct_k,
            self.duv,
            self.black_nits,
            self.gamma_avg
        )
    }
}
