//! The evenness check: white and 50% grey at the points of a grid, each compared with the centre, with the limits in
//! `data/uniformity.toml` (ISO 12646 style: a point is good within 10% of the centre's luminance and 0.004 du'v').
//! The result feeds the best-screen score and is kept in the screen's history.

use crate::{
    data::read_toml,
    paths,
    solve::{uv, uv_distance},
    ti3::Ti3,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Grid {
    pub size: usize,
    pub minutes: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Limits {
    pub good_lum_pct: f64,
    pub good_duv: f64,
    pub fair_lum_pct: f64,
    pub fair_duv: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScoreRule {
    pub worst_lum_pct: f64,
    pub worst_duv: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub levels: [f64; 2],
    pub patch_scale: f64,
    pub reach: f64,
    pub default_grid: String,
    pub grid: BTreeMap<String, Grid>,
    pub limits: Limits,
    pub score: ScoreRule,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("uniformity.toml"))
}

/// One point of the grid: its place in the grid and where the patch is drawn (`-P ho,vo`, 0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub row: usize,
    pub col: usize,
    pub ho: f64,
    pub vo: f64,
}

/// The points of an `n` by `n` grid, row by row. `reach` is how far the outer points are from the centre, as a share of
/// the way to the edge.
pub fn points(n: usize, reach: f64) -> Vec<Point> {
    let at = |i: usize| {
        if n < 2 {
            0.5
        } else {
            0.5 + (i as f64 / (n - 1) as f64 - 0.5) * reach
        }
    };
    (0..n)
        .flat_map(|r| {
            (0..n).map(move |c| Point {
                row: r,
                col: c,
                ho: 0.0,
                vo: 0.0,
            })
        })
        .map(|p| Point {
            ho: at(p.col),
            vo: at(p.row),
            ..p
        })
        .collect()
}

/// The centre of the grid (the reference for every other point).
pub fn centre(n: usize) -> (usize, usize) {
    (n / 2, n / 2)
}

/// The two readings at one point (absolute XYZ of white and of 50% grey).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Reading {
    pub white: [f64; 3],
    pub grey: [f64; 3],
}

impl Reading {
    pub fn from_ti3(t: &Ti3, levels: [f64; 2]) -> Result<Reading> {
        Ok(Reading {
            white: t
                .grey(levels[0])
                .context("no white patch in the reading")?
                .xyz,
            grey: t
                .grey(levels[1])
                .context("no grey patch in the reading")?
                .xyz,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Band {
    Good,
    Fair,
    Poor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointResult {
    pub row: usize,
    pub col: usize,
    /// Luminance against the centre, percent (signed), for white and for grey.
    pub white_lum_pct: f64,
    pub grey_lum_pct: f64,
    /// u'v' distance from the centre's, for white and for grey.
    pub white_duv: f64,
    pub grey_duv: f64,
    pub band: Band,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Summary {
    pub size: usize,
    pub points: Vec<PointResult>,
    pub worst_lum_pct: f64,
    pub worst_duv: f64,
    pub good: usize,
    /// Every point is good.
    pub pass: bool,
    /// 0 to 1, for the best-screen score.
    pub score: f64,
    /// `YYYY-MM-DD`.
    pub date: String,
}

fn band(cfg: &Limits, lum: f64, duv: f64) -> Band {
    if lum.abs() <= cfg.good_lum_pct && duv <= cfg.good_duv {
        Band::Good
    } else if lum.abs() <= cfg.fair_lum_pct && duv <= cfg.fair_duv {
        Band::Fair
    } else {
        Band::Poor
    }
}

/// Work out the grid from its readings (row-major, `size * size` of them, the centre among them).
pub fn analyse(cfg: &Config, size: usize, readings: &[Reading]) -> Result<Summary> {
    anyhow::ensure!(
        readings.len() == size * size,
        "the evenness check needs {} readings, got {}",
        size * size,
        readings.len()
    );
    let (cr, cc) = centre(size);
    let c = readings[cr * size + cc];
    anyhow::ensure!(
        c.white[1] > 0.0 && c.grey[1] > 0.0,
        "the centre reading has no light"
    );
    let rel = |a: f64, b: f64| (a - b) / b * 100.0;
    let mut points = vec![];
    for (i, r) in readings.iter().enumerate() {
        let (row, col) = (i / size, i % size);
        let white_lum_pct = rel(r.white[1], c.white[1]);
        let grey_lum_pct = rel(r.grey[1], c.grey[1]);
        let white_duv = uv_distance(uv(r.white), uv(c.white));
        let grey_duv = uv_distance(uv(r.grey), uv(c.grey));
        let lum = white_lum_pct.abs().max(grey_lum_pct.abs());
        let duv = white_duv.max(grey_duv);
        points.push(PointResult {
            row,
            col,
            white_lum_pct,
            grey_lum_pct,
            white_duv,
            grey_duv,
            band: band(&cfg.limits, lum, duv),
        });
    }
    let worst_lum_pct = points
        .iter()
        .map(|p| p.white_lum_pct.abs().max(p.grey_lum_pct.abs()))
        .fold(0.0, f64::max);
    let worst_duv = points
        .iter()
        .map(|p| p.white_duv.max(p.grey_duv))
        .fold(0.0, f64::max);
    let lum_score = 1.0 - (worst_lum_pct / cfg.score.worst_lum_pct).min(1.0);
    let duv_score = 1.0 - (worst_duv / cfg.score.worst_duv).min(1.0);
    let good = points.iter().filter(|p| p.band == Band::Good).count();
    Ok(Summary {
        size,
        pass: good == points.len(),
        good,
        worst_lum_pct,
        worst_duv,
        score: lum_score.min(duv_score),
        date: chrono::Local::now().format("%Y-%m-%d").to_string(),
        points,
    })
}
