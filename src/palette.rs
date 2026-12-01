//! Physical colour palette verification (ColorChecker Classic 24 patches) and viewing-light matching.
//!
//! Uses CIEDE2000 (Delta E 2000) in CIE Lab against the standard D65 sRGB ColorChecker Classic targets, and computes
//! paper-white brightness and illuminant advice from ambient room-light readings (`spotread -a`).

use crate::{data::read_toml, paths, ti3::Ti3};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct Limits {
    pub pass_avg: f64,
    pub pass_max: f64,
    pub pass_skin: f64,
    pub close_avg: f64,
    pub close_max: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ViewingLight {
    pub d50_xy: [f64; 2],
    pub d65_xy: [f64; 2],
    pub min_lux: f64,
    pub ideal_lux_low: f64,
    pub ideal_lux_high: f64,
    pub lux_to_nits: f64,
    pub min_nits: f64,
    pub max_nits: f64,
    pub warm_cct_k: f64,
    pub cool_cct_k: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatchSpec {
    pub id: u8,
    pub name: String,
    /// "skin", "natural", "primary", or "neutral".
    pub group: String,
    pub srgb: [u8; 3],
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaletteConfig {
    pub limits: Limits,
    pub viewing_light: ViewingLight,
    pub patch: Vec<PatchSpec>,
}

pub fn load() -> Result<PaletteConfig> {
    read_toml(&paths::data_dir().join("palette.toml"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Pass,
    Close,
    Off,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Pass => "Pass",
            Verdict::Close => "Close",
            Verdict::Off => "Needs calibration",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchResult {
    pub id: u8,
    pub name: String,
    pub group: String,
    pub target_srgb: [u8; 3],
    pub measured_srgb: [u8; 3],
    pub de2000: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaletteReport {
    pub patches: Vec<PatchResult>,
    pub avg_de: f64,
    pub max_de: f64,
    pub skin_avg_de: f64,
    pub neutral_avg_de: f64,
    pub white_nits: f64,
    pub verdict: Verdict,
    pub worst: Vec<(String, f64)>,
}

#[derive(Debug, Clone)]
pub struct LightAdvice {
    pub lux: f64,
    pub cct_k: Option<f64>,
    pub recommended_nits: f64,
    pub illuminant: &'static str,
    pub target_xy: [f64; 2],
    pub warning: Option<String>,
}

/// Evaluate a `.ti3` measurement (either `colorchecker.ti1` or `verify.ti1`) against the 24 ColorChecker patches.
pub fn evaluate_ti3(cfg: &PaletteConfig, ti3: &Ti3) -> Result<PaletteReport> {
    // Find the white patch (RGB near 100,100,100) for white-point scaling.
    let white = ti3
        .patches
        .iter()
        .find(|p| p.rgb[0] > 99.0 && p.rgb[1] > 99.0 && p.rgb[2] > 99.0)
        .or_else(|| {
            ti3.patches
                .iter()
                .max_by(|a, b| a.xyz[1].total_cmp(&b.xyz[1]))
        })
        .ok_or_else(|| anyhow::anyhow!("the measurement file has no patches"))?;
    let white_y = white.xyz[1].max(1e-6);

    // Reference D65 white point (Y = 1.0).
    const D65: [f64; 3] = [0.95047, 1.0, 1.08883];

    let mut results = Vec::with_capacity(cfg.patch.len());
    for spec in &cfg.patch {
        let tgt_pct = [
            f64::from(spec.srgb[0]) * 100.0 / 255.0,
            f64::from(spec.srgb[1]) * 100.0 / 255.0,
            f64::from(spec.srgb[2]) * 100.0 / 255.0,
        ];
        // Match the closest RGB patch in the .ti3 within 1.5% per channel.
        let found = ti3.patches.iter().find(|p| {
            (p.rgb[0] - tgt_pct[0]).abs() < 1.5
                && (p.rgb[1] - tgt_pct[1]).abs() < 1.5
                && (p.rgb[2] - tgt_pct[2]).abs() < 1.5
        });
        let Some(m) = found else {
            continue;
        };
        let target_xyz = srgb_to_xyz(spec.srgb);
        let meas_xyz = [m.xyz[0] / white_y, m.xyz[1] / white_y, m.xyz[2] / white_y];
        let target_lab = xyz_to_lab(target_xyz, D65);
        let meas_lab = xyz_to_lab(meas_xyz, D65);
        let de2000 = ciede2000(target_lab, meas_lab);
        results.push(PatchResult {
            id: spec.id,
            name: spec.name.clone(),
            group: spec.group.clone(),
            target_srgb: spec.srgb,
            measured_srgb: xyz_to_srgb(meas_xyz),
            de2000,
        });
    }
    if results.is_empty() {
        bail!("none of the 24 ColorChecker patches were found in this measurement file");
    }
    Ok(summarize(cfg, results, white_y))
}

/// Realistic preview report for screenshot runs and offline inspection (measures nothing).
pub fn synthetic_report(cfg: &PaletteConfig) -> PaletteReport {
    // Small deterministic per-patch offsets so the preview looks like a real well-calibrated screen.
    let deltas = [
        0.52, 0.41, 0.78, 0.64, 0.91, 0.55, 1.12, 0.88, 0.73, 1.05, 0.61, 0.84, 1.24, 0.69, 0.95,
        0.58, 0.81, 0.74, 0.22, 0.31, 0.38, 0.44, 0.49, 0.62,
    ];
    let results: Vec<PatchResult> = cfg
        .patch
        .iter()
        .enumerate()
        .map(|(i, p)| PatchResult {
            id: p.id,
            name: p.name.clone(),
            group: p.group.clone(),
            target_srgb: p.srgb,
            measured_srgb: p.srgb,
            de2000: deltas[i % deltas.len()],
        })
        .collect();
    summarize(cfg, results, 118.4)
}

fn summarize(cfg: &PaletteConfig, patches: Vec<PatchResult>, white_nits: f64) -> PaletteReport {
    let avg = |iter: Box<dyn Iterator<Item = f64> + '_>| {
        let vals: Vec<f64> = iter.collect();
        if vals.is_empty() {
            0.0
        } else {
            vals.iter().sum::<f64>() / vals.len() as f64
        }
    };
    let avg_de = avg(Box::new(patches.iter().map(|p| p.de2000)));
    let max_de = patches.iter().map(|p| p.de2000).fold(0.0_f64, f64::max);
    let skin_avg_de = avg(Box::new(
        patches
            .iter()
            .filter(|p| p.group == "skin")
            .map(|p| p.de2000),
    ));
    let neutral_avg_de = avg(Box::new(
        patches
            .iter()
            .filter(|p| p.group == "neutral")
            .map(|p| p.de2000),
    ));
    let l = &cfg.limits;
    let verdict = if avg_de <= l.pass_avg && max_de <= l.pass_max && skin_avg_de <= l.pass_skin {
        Verdict::Pass
    } else if avg_de <= l.close_avg && max_de <= l.close_max {
        Verdict::Close
    } else {
        Verdict::Off
    };
    let mut ranked: Vec<(String, f64)> =
        patches.iter().map(|p| (p.name.clone(), p.de2000)).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.truncate(3);
    PaletteReport {
        patches,
        avg_de,
        max_de,
        skin_avg_de,
        neutral_avg_de,
        white_nits,
        verdict,
        worst: ranked,
    }
}

/// Advice for matching a physical swatch card / print under the measured room light.
pub fn viewing_light_advice(cfg: &PaletteConfig, lux: f64, xy: Option<[f64; 2]>) -> LightAdvice {
    let vl = &cfg.viewing_light;
    let recommended_nits = (lux * vl.lux_to_nits)
        .clamp(vl.min_nits, vl.max_nits)
        .round();
    let cct_k = xy.and_then(|[x, y]| mccamy_cct(x, y));
    let (illuminant, target_xy) = match cct_k {
        Some(k) if k < 5750.0 => ("D50 (5000 K, print standard)", vl.d50_xy),
        _ => ("D65 (6500 K, daylight standard)", vl.d65_xy),
    };
    let warning = if lux < vl.min_lux {
        Some(format!(
            "The light on the physical palette is very dim ({lux:.0} lux). Aim for {:.0}–{:.0} lux of even, neutral light so dark swatches are readable.",
            vl.ideal_lux_low, vl.ideal_lux_high
        ))
    } else if let Some(k) = cct_k {
        if k < vl.warm_cct_k {
            Some(format!(
                "The light on the physical palette is very warm ({k:.0} K). Physical swatches will look yellower than on screen unless you use a 5000 K (D50) or 6500 K (D65) high-CRI lamp."
            ))
        } else if k > vl.cool_cct_k {
            Some(format!(
                "The light on the physical palette is very cool ({k:.0} K). Physical swatches will look bluer than on screen unless you use a neutral 5000 K–6500 K lamp."
            ))
        } else {
            None
        }
    } else {
        None
    };
    LightAdvice {
        lux,
        cct_k,
        recommended_nits,
        illuminant,
        target_xy,
        warning,
    }
}

/// Correlated colour temperature (Kelvin) from CIE 1931 xy using McCamy's cubic approximation.
pub fn mccamy_cct(x: f64, y: f64) -> Option<f64> {
    let denom = 0.1858 - y;
    if denom.abs() < 1e-6 {
        return None;
    }
    let n = (x - 0.3320) / denom;
    let cct = 449.0 * n.powi(3) + 3525.0 * n.powi(2) + 6823.3 * n + 5520.33;
    (1500.0..=25000.0).contains(&cct).then_some(cct)
}

fn srgb_to_linear(u: u8) -> f64 {
    let c = f64::from(u) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f64) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// sRGB (D65) to relative CIE XYZ (Y = 1.0 for white).
pub fn srgb_to_xyz(rgb: [u8; 3]) -> [f64; 3] {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);
    [
        0.4124564 * r + 0.3575761 * g + 0.1804375 * b,
        0.2126729 * r + 0.7151522 * g + 0.0721750 * b,
        0.0193339 * r + 0.1191920 * g + 0.9503041 * b,
    ]
}

/// Relative CIE XYZ (D65, Y = 1.0) to clamped 8-bit sRGB.
pub fn xyz_to_srgb(xyz: [f64; 3]) -> [u8; 3] {
    let [x, y, z] = xyz;
    let r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z;
    let g = -0.9692660 * x + 1.8760108 * y + 0.0415560 * z;
    let b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z;
    [linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(b)]
}

fn xyz_to_lab(xyz: [f64; 3], white: [f64; 3]) -> [f64; 3] {
    let f = |t: f64| {
        if t > 0.008856451679 {
            t.cbrt()
        } else {
            7.787037037 * t + 16.0 / 116.0
        }
    };
    let fx = f((xyz[0] / white[0]).max(0.0));
    let fy = f((xyz[1] / white[1]).max(0.0));
    let fz = f((xyz[2] / white[2]).max(0.0));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Exact CIEDE2000 colour difference (Sharma, Wu, Dalal 2005).
pub fn ciede2000(lab1: [f64; 3], lab2: [f64; 3]) -> f64 {
    let [l1, a1, b1] = lab1;
    let [l2, a2, b2] = lab2;
    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let c_bar = 0.5 * (c1 + c2);
    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + 25.0_f64.powi(7))).sqrt());
    let a1p = (1.0 + g) * a1;
    let a2p = (1.0 + g) * a2;
    let c1p = a1p.hypot(b1);
    let c2p = a2p.hypot(b2);
    let h_deg = |b: f64, ap: f64| {
        if ap == 0.0 && b == 0.0 {
            0.0
        } else {
            let h = b.atan2(ap).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let h1p = h_deg(b1, a1p);
    let h2p = h_deg(b2, a2p);

    let dlp = l2 - l1;
    let dcp = c2p - c1p;
    let dhp = if c1p * c2p == 0.0 {
        0.0
    } else {
        let diff = h2p - h1p;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };
    let d_big_hp = 2.0 * (c1p * c2p).sqrt() * (dhp / 2.0).to_radians().sin();

    let l_bar_p = 0.5 * (l1 + l2);
    let c_bar_p = 0.5 * (c1p + c2p);
    let h_bar_p = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        0.5 * (h1p + h2p)
    } else if h1p + h2p < 360.0 {
        0.5 * (h1p + h2p + 360.0)
    } else {
        0.5 * (h1p + h2p - 360.0)
    };

    let t = 1.0 - 0.17 * (h_bar_p - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_bar_p).to_radians().cos()
        + 0.32 * (3.0 * h_bar_p + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_bar_p - 63.0).to_radians().cos();
    let d_theta = 30.0 * (-((h_bar_p - 275.0) / 25.0).powi(2)).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let rc = 2.0 * (c_bar_p7 / (c_bar_p7 + 25.0_f64.powi(7))).sqrt();
    let l50 = (l_bar_p - 50.0).powi(2);
    let sl = 1.0 + (0.015 * l50) / (20.0 + l50).sqrt();
    let sc = 1.0 + 0.045 * c_bar_p;
    let sh = 1.0 + 0.015 * c_bar_p * t;
    let rt = -(2.0 * d_theta).to_radians().sin() * rc;

    let dl = dlp / sl;
    let dc = dcp / sc;
    let dh = d_big_hp / sh;
    (dl * dl + dc * dc + dh * dh + rt * dc * dh).max(0.0).sqrt()
}
