//! ArgyllCMS `.ti3` (CGATS) reader. Values come back in absolute cd/m2.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Patch {
    /// Device values in percent, 0..100.
    pub rgb: [f64; 3],
    /// Absolute XYZ in cd/m2.
    pub xyz: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Ti3 {
    pub patches: Vec<Patch>,
}

impl Ti3 {
    pub fn read(path: &Path) -> Result<Ti3> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("cannot parse {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Ti3> {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        // dispread normalises XYZ to Y=100 for white and keeps the real white in LUMINANCE_XYZ_CDM2 (the same
        // scaling as cal-lib.ps1: absolute = value * Y_white / 100). Without the line the values are used as they are.
        let scale = lines
            .iter()
            .find_map(|l| l.strip_prefix("LUMINANCE_XYZ_CDM2"))
            .and_then(|r| {
                r.trim()
                    .trim_matches('"')
                    .split_whitespace()
                    .nth(1)
                    .and_then(|y| y.parse::<f64>().ok())
            })
            .map_or(1.0, |y| y / 100.0);
        let fmt_at = lines
            .iter()
            .position(|l| *l == "BEGIN_DATA_FORMAT")
            .context("no BEGIN_DATA_FORMAT")?;
        let fields: Vec<&str> = lines[fmt_at + 1].split_whitespace().collect();
        let col: HashMap<&str, usize> = fields.iter().enumerate().map(|(i, f)| (*f, i)).collect();
        let idx = |n: &str| {
            col.get(n)
                .copied()
                .with_context(|| format!("no {n} column"))
        };
        let (ir, ig, ib) = (idx("RGB_R")?, idx("RGB_G")?, idx("RGB_B")?);
        let (ix, iy, iz) = (idx("XYZ_X")?, idx("XYZ_Y")?, idx("XYZ_Z")?);
        let start = lines
            .iter()
            .position(|l| *l == "BEGIN_DATA")
            .context("no BEGIN_DATA")?
            + 1;
        let end = lines
            .iter()
            .position(|l| *l == "END_DATA")
            .context("no END_DATA")?;
        let mut patches = Vec::new();
        for l in &lines[start..end] {
            let v: Vec<f64> = l
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            if v.len() < fields.len() {
                bail!("short data row: {l}");
            }
            patches.push(Patch {
                rgb: [v[ir], v[ig], v[ib]],
                xyz: [v[ix] * scale, v[iy] * scale, v[iz] * scale],
            });
        }
        Ok(Ti3 { patches })
    }

    /// The patch at these device percentages (tolerance 0.01), as Find-Rgb does in the seed scripts.
    pub fn find(&self, r: f64, g: f64, b: f64) -> Option<&Patch> {
        self.patches.iter().find(|p| {
            (p.rgb[0] - r).abs() < 0.01
                && (p.rgb[1] - g).abs() < 0.01
                && (p.rgb[2] - b).abs() < 0.01
        })
    }

    pub fn grey(&self, pct: f64) -> Option<&Patch> {
        self.find(pct, pct, pct)
    }
}
