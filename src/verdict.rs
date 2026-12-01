//! The report as data (`Page`), built only from measured analyses; words and limits are in `data/report.toml`.

use crate::{
    analyse::Analysis,
    argyll::Curve,
    data::read_toml,
    paths,
    report::Change,
    solve::{uv_distance, uv_from_xy},
    ti3::Patch,
    uniformity::Summary,
    validate::expected_relative,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Score {
    pub points_per_unit: f64,
    pub explain: String,
    pub good: f64,
    pub fair: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Limits {
    pub de_unseen: f64,
    pub de_good: f64,
    pub de_visible: f64,
    pub duv_unseen: f64,
    pub duv_good: f64,
    pub tone_unseen: f64,
    pub tone_good: f64,
    pub tone_from_pct: f64,
    pub nits_pct_good: f64,
    pub max_pct: f64,
    pub min_pct: f64,
    pub worse_share: f64,
    pub range_short_pct: f64,
    pub range_changed_pct: f64,
    pub contrast_normal_min: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct DidRule {
    #[serde(rename = "match")]
    needle: String,
    down: Option<String>,
    up: Option<String>,
    set: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub score: Score,
    pub limits: Limits,
    headline: BTreeMap<String, String>,
    words: BTreeMap<String, String>,
    stat: BTreeMap<String, toml::Table>,
    cannot: BTreeMap<String, String>,
    did: Vec<DidRule>,
    did_extra: BTreeMap<String, String>,
    /// `light` and `dark`, each a map of CSS colour names.
    pub colours: BTreeMap<String, BTreeMap<String, String>>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("report.toml"))
}

/// Read once for the window, which draws the finish screen every frame.
pub fn shared() -> Option<&'static Config> {
    static CFG: std::sync::OnceLock<Option<Config>> = std::sync::OnceLock::new();
    CFG.get_or_init(|| config().ok()).as_ref()
}

/// Replace each `{name}` in `t` with its value.
pub(crate) fn fill(t: &str, vars: &[(&str, String)]) -> String {
    let mut s = t.to_string();
    for (k, v) in vars {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

impl Config {
    /// A word from `[words]`; a missing one shows its key so the gap is visible.
    pub fn word(&self, key: &str) -> String {
        self.words
            .get(key)
            .cloned()
            .unwrap_or_else(|| format!("[{key}]"))
    }

    pub fn stat_word(&self, stat: &str, key: &str) -> String {
        self.stat
            .get(stat)
            .and_then(|t| t.get(key))
            .and_then(|v| v.as_str())
            .map_or_else(|| format!("[{stat}.{key}]"), str::to_string)
    }

    fn tint_word(&self, tint: (&str, Option<&str>)) -> String {
        let w = |k: &str| {
            self.stat
                .get("white")
                .and_then(|t| t.get("tint"))
                .and_then(|t| t.get(k))
                .and_then(|v| v.as_str())
                .map_or_else(|| k.to_string(), str::to_string)
        };
        match tint.1 {
            Some(b) => fill(&w("pair"), &[("a", w(tint.0)), ("b", w(b))]),
            None => w(tint.0),
        }
    }
}

/// What the screen was aimed at, kept with the report so it can be drawn again later.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AimSpec {
    pub title: String,
    /// The target's plain sentence ("Films and games in a dim room."), shown under the screen's name.
    #[serde(default)]
    pub note: Option<String>,
    pub white_xy: [f64; 2],
    /// "power", "bt1886" or "srgb".
    pub curve: String,
    pub gamma: Option<f64>,
    pub nits: Option<f64>,
}

impl AimSpec {
    pub fn curve(&self) -> Curve {
        match self.curve.as_str() {
            "bt1886" => Curve::Bt1886(self.gamma.unwrap_or(2.4)),
            "srgb" => Curve::Srgb,
            _ => Curve::Power(self.gamma.unwrap_or(2.2)),
        }
    }

    pub fn from_goal(title: &str, note: Option<String>, g: &crate::jobs::Goal) -> AimSpec {
        let (curve, gamma) = match g.curve {
            Curve::Bt1886(v) => ("bt1886", Some(v)),
            Curve::Srgb => ("srgb", None),
            Curve::Power(v) => ("power", Some(v)),
        };
        AimSpec {
            title: title.to_string(),
            note,
            white_xy: g.white_xy,
            curve: curve.into(),
            gamma,
            nits: g.nits,
        }
    }

    pub fn from_target(t: &crate::data::Target) -> AimSpec {
        AimSpec {
            title: t.title.clone(),
            note: Some(t.note.clone()).filter(|n| !n.is_empty()),
            white_xy: t.white_xy,
            curve: t.curve.clone(),
            gamma: t.gamma,
            nits: t.nits,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Good,
    Fair,
    Bad,
    Info,
}

#[derive(Debug, Clone)]
pub enum Visual {
    /// An error on a line from 0 to `max`, the "can't see" zone under `unseen`, a dot for before and after.
    Scale {
        before: Option<f64>,
        after: Option<f64>,
        unseen: f64,
        max: f64,
    },
    /// Grey steps 0 to 100 % as shown (0 to 1 display values), the goal's row first.
    Ramp {
        goal: Vec<f64>,
        before: Option<Vec<f64>>,
        after: Option<Vec<f64>>,
    },
    /// Brightness bars against the goal.
    Bars {
        before: Option<f64>,
        after: Option<f64>,
        goal: Option<f64>,
    },
    /// The gamut chart of `gamut.rs`.
    Gamut {
        primaries: [[f64; 2]; 3],
        white_uv: [f64; 2],
    },
    None,
}

#[derive(Debug, Clone)]
pub struct Stat {
    pub id: String,
    pub label: String,
    pub explain: String,
    pub before: Option<String>,
    pub after: Option<String>,
    /// The verdict in one plain sentence.
    pub line: String,
    pub mark: Mark,
    pub visual: Visual,
    /// The real numbers and terms, for the fold.
    pub fold: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Page {
    /// False for a check of the screen as found (no after).
    pub has_after: bool,
    pub headline: String,
    pub score_before: Option<u32>,
    pub score_after: Option<u32>,
    /// One word for the latest score's band ("Accurate").
    pub score_band: String,
    pub score_explain: String,
    pub stats: Vec<Stat>,
    pub did: Vec<String>,
    pub cannot: Vec<String>,
    /// The after measured worse than before: offer to put the old settings back.
    pub worse: bool,
}

fn xyz_of_xy(xy: [f64; 2], y: f64) -> [f64; 3] {
    [xy[0] / xy[1] * y, y, (1.0 - xy[0] - xy[1]) / xy[1] * y]
}

fn lab(xyz: [f64; 3], white: [f64; 3]) -> [f64; 3] {
    let f = |t: f64| {
        if t > 216.0 / 24389.0 {
            t.cbrt()
        } else {
            (24389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (
        f(xyz[0] / white[0]),
        f(xyz[1] / white[1]),
        f(xyz[2] / white[2]),
    );
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIEDE2000 (Sharma, Wu and Dalal 2005), kL = kC = kH = 1.
pub fn de2000(a: [f64; 3], b: [f64; 3]) -> f64 {
    use std::f64::consts::PI;
    let deg = |r: f64| r * 180.0 / PI;
    let rad = |d: f64| d * PI / 180.0;
    let c1 = a[1].hypot(a[2]);
    let c2 = b[1].hypot(b[2]);
    let cbar = (c1 + c2) / 2.0;
    let g = 0.5 * (1.0 - (cbar.powi(7) / (cbar.powi(7) + 25f64.powi(7))).sqrt());
    let (a1, a2) = (a[1] * (1.0 + g), b[1] * (1.0 + g));
    let (c1p, c2p) = (a1.hypot(a[2]), a2.hypot(b[2]));
    let hue = |x: f64, y: f64| {
        if x == 0.0 && y == 0.0 {
            0.0
        } else {
            let h = deg(y.atan2(x));
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let (h1, h2) = (hue(a1, a[2]), hue(a2, b[2]));
    let dl = b[0] - a[0];
    let dc = c2p - c1p;
    let dh = if c1p * c2p == 0.0 {
        0.0
    } else if (h2 - h1).abs() <= 180.0 {
        h2 - h1
    } else if h2 - h1 > 180.0 {
        h2 - h1 - 360.0
    } else {
        h2 - h1 + 360.0
    };
    let dhh = 2.0 * (c1p * c2p).sqrt() * rad(dh / 2.0).sin();
    let lbar = (a[0] + b[0]) / 2.0;
    let cbarp = (c1p + c2p) / 2.0;
    let hbar = if c1p * c2p == 0.0 {
        h1 + h2
    } else if (h1 - h2).abs() <= 180.0 {
        (h1 + h2) / 2.0
    } else if h1 + h2 < 360.0 {
        (h1 + h2 + 360.0) / 2.0
    } else {
        (h1 + h2 - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * rad(hbar - 30.0).cos()
        + 0.24 * rad(2.0 * hbar).cos()
        + 0.32 * rad(3.0 * hbar + 6.0).cos()
        - 0.20 * rad(4.0 * hbar - 63.0).cos();
    let sl = 1.0 + 0.015 * (lbar - 50.0).powi(2) / (20.0 + (lbar - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cbarp;
    let sh = 1.0 + 0.015 * cbarp * t;
    let dtheta = 30.0 * (-((hbar - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (cbarp.powi(7) / (cbarp.powi(7) + 25f64.powi(7))).sqrt();
    let rt = -rad(2.0 * dtheta).sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dhh / sh).powi(2) + rt * (dc / sc) * (dhh / sh))
        .sqrt()
}

/// RGB (linear, 0 to 1) to XYZ for sRGB primaries and the given white, with white at Y = 1.
fn rgb_matrix(white_xy: [f64; 2]) -> [[f64; 3]; 3] {
    let p = crate::analyse::SRGB_PRIMARIES.map(|xy| xyz_of_xy(xy, 1.0));
    let w = xyz_of_xy(white_xy, 1.0);
    let m = [
        [p[0][0], p[1][0], p[2][0]],
        [p[0][1], p[1][1], p[2][1]],
        [p[0][2], p[1][2], p[2][2]],
    ];
    let s = solve3(m, w);
    [
        [m[0][0] * s[0], m[0][1] * s[1], m[0][2] * s[2]],
        [m[1][0] * s[0], m[1][1] * s[1], m[1][2] * s[2]],
        [m[2][0] * s[0], m[2][1] * s[1], m[2][2] * s[2]],
    ]
}

fn solve3(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(m);
    let col = |i: usize| {
        let mut c = m;
        for r in 0..3 {
            c[r][i] = v[r];
        }
        det(c) / d
    };
    [col(0), col(1), col(2)]
}

fn same_rgb(a: &Patch, b: &Patch) -> bool {
    (0..3).all(|i| (a.rgb[i] - b.rgb[i]).abs() < 0.01)
}

/// Average and worst delta E 2000 and the count of the patches in `only` (all when `None`), against the calibration's goal.
pub fn accuracy(a: &Analysis, aim: &AimSpec, only: Option<&[Patch]>) -> Option<(f64, f64, usize)> {
    let white = a
        .patches
        .iter()
        .find(|p| p.rgb.iter().all(|c| (c - 100.0).abs() < 0.01))?;
    let yw = white.xyz[1];
    let yk = a.black_nits.max(0.0);
    if yw <= 0.0 {
        return None;
    }
    let ref_white = xyz_of_xy(aim.white_xy, yw);
    let m = rgb_matrix(aim.white_xy);
    let curve = aim.curve();
    let mut des = vec![];
    for p in a
        .patches
        .iter()
        .filter(|p| only.is_none_or(|o| o.iter().any(|q| same_rgb(p, q))))
    {
        let rel = p.rgb.map(|c| expected_relative(&curve, c / 100.0, yw, yk));
        let lin: [f64; 3] = std::array::from_fn(|r| (0..3).map(|c| m[r][c] * rel[c]).sum());
        let black = xyz_of_xy(aim.white_xy, yk);
        let expected: [f64; 3] = std::array::from_fn(|i| black[i] + (yw - yk) * lin[i]);
        des.push(de2000(lab(expected, ref_white), lab(p.xyz, ref_white)));
    }
    if des.is_empty() {
        return None;
    }
    let avg = des.iter().sum::<f64>() / des.len() as f64;
    let worst = des.iter().copied().fold(0.0, f64::max);
    Some((avg, worst, des.len()))
}

/// CIE 1960 uv of a black body (Krystek 1985), as u'v'.
fn planck_uv(t: f64) -> [f64; 2] {
    let u = (0.860_117_757 + 1.541_182_54e-4 * t + 1.286_412_12e-7 * t * t)
        / (1.0 + 8.424_202_35e-4 * t + 7.081_451_63e-7 * t * t);
    let v = (0.317_398_726 + 4.228_062_45e-5 * t + 4.204_816_91e-8 * t * t)
        / (1.0 - 2.897_418_16e-5 * t + 1.614_560_53e-7 * t * t);
    [u, 1.5 * v]
}

/// Which way a white leans: along the black-body line, across it, or both when the smaller is at least half the larger.
pub fn tint(white_uv: [f64; 2], goal_uv: [f64; 2]) -> (&'static str, Option<&'static str>) {
    let (a, b) = (planck_uv(6000.0), planck_uv(7000.0));
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let t = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
    // The normal with a positive v' part: above the black-body line is greener.
    let n = if t[0] < 0.0 {
        [t[1], -t[0]]
    } else {
        [-t[1], t[0]]
    };
    let d = [white_uv[0] - goal_uv[0], white_uv[1] - goal_uv[1]];
    let along = d[0] * t[0] + d[1] * t[1];
    let across = d[0] * n[0] + d[1] * n[1];
    let warm = if along > 0.0 { "blue" } else { "yellow" };
    let hue = if across > 0.0 { "green" } else { "pink" };
    let (first, second, big, small) = if along.abs() >= across.abs() {
        (warm, hue, along.abs(), across.abs())
    } else {
        (hue, warm, across.abs(), along.abs())
    };
    (first, (small >= big * 0.5).then_some(second))
}

fn lstar(y: f64) -> f64 {
    if y > 216.0 / 24389.0 {
        116.0 * y.cbrt() - 16.0
    } else {
        24389.0 / 27.0 * y
    }
}

fn srgb_oetf(y: f64) -> f64 {
    let y = y.clamp(0.0, 1.0);
    if y <= 0.003_130_8 {
        12.92 * y
    } else {
        1.055 * y.powf(1.0 / 2.4) - 0.055
    }
}

/// Signed lightness error (measured minus goal, L*) per grey step from `from_pct`.
fn tone_signed(a: &Analysis, curve: &Curve, from_pct: f64) -> Vec<(f64, f64)> {
    let (yw, yk) = (a.white_nits, a.black_nits);
    if yw <= 0.0 {
        return vec![];
    }
    a.gamma_steps
        .iter()
        .filter(|(p, g)| *p >= from_pct && g.is_finite())
        .map(|(p, g)| {
            let m = (yk + (yw - yk) * (p / 100.0).powf(*g)) / yw;
            let e = (yk + (yw - yk) * expected_relative(curve, p / 100.0, yw, yk)) / yw;
            (*p, lstar(m) - lstar(e))
        })
        .collect()
}

fn tone_avg(a: &Analysis, curve: &Curve, from_pct: f64) -> Option<f64> {
    let s = tone_signed(a, curve, from_pct);
    (!s.is_empty()).then(|| s.iter().map(|(_, e)| e.abs()).sum::<f64>() / s.len() as f64)
}

/// The grey steps as the screen showed them, as display values (0 to 1), steps 0, 10 ... 100.
fn ramp_of(a: &Analysis) -> Vec<f64> {
    let (yw, yk) = (a.white_nits.max(1e-9), a.black_nits.max(0.0));
    let mut v = vec![srgb_oetf(yk / yw)];
    for i in 1..10 {
        let p = f64::from(i) * 10.0;
        let rel = a
            .gamma_steps
            .iter()
            .find(|(q, _)| (*q - p).abs() < 0.5)
            .map_or((p / 100.0).powf(a.gamma_avg), |(_, g)| (p / 100.0).powf(*g));
        v.push(srgb_oetf((yk + (yw - yk) * rel) / yw));
    }
    v.push(1.0);
    v
}

fn ramp_goal(aim: &AimSpec, a: &Analysis) -> Vec<f64> {
    let (yw, yk) = (a.white_nits.max(1e-9), a.black_nits.max(0.0));
    let c = aim.curve();
    (0..=10)
        .map(|i| {
            let p = f64::from(i) / 10.0;
            srgb_oetf((yk + (yw - yk) * expected_relative(&c, p, yw, yk)) / yw)
        })
        .collect()
}

/// An error stat's limits: under `unseen` no one can see it, under `good` it is within tolerance.
#[derive(Clone, Copy)]
struct Band {
    unseen: f64,
    good: f64,
}

impl Band {
    fn mark(self, v: f64) -> Mark {
        if v <= self.unseen {
            Mark::Good
        } else if v <= self.good {
            Mark::Fair
        } else {
            Mark::Bad
        }
    }
}

/// How an error stat moved between two readings: a percentage only when it is honest.
enum Outcome {
    Improved(f64),
    /// Within the tolerance before; the percentage when it still moved closer.
    AlreadyGood(Option<f64>),
    Worse,
    Same,
}

fn compare_errors(l: &Limits, before: f64, after: f64, band: Band) -> Outcome {
    if after > before * (1.0 + l.worse_share) && after > band.unseen {
        return Outcome::Worse;
    }
    if before <= band.good && after <= band.good {
        let pct = if before > 0.0 {
            ((before - after) / before * 100.0).round()
        } else {
            0.0
        };
        return Outcome::AlreadyGood((pct >= l.min_pct).then_some(pct.min(l.max_pct)));
    }
    let pct = ((before - after) / before * 100.0).round();
    if pct < l.min_pct {
        Outcome::Same
    } else {
        Outcome::Improved(pct.min(l.max_pct))
    }
}

/// The line and mark of an error stat read before and after; `improved` words a gain, `same` the screen as it is now.
/// `shown` is the before and after as the stat shows them, for the percentage line of a stat that was already good.
#[allow(clippy::too_many_arguments)]
fn compared(
    cfg: &Config,
    id: &str,
    shown: (String, String),
    before: f64,
    after: f64,
    band: Band,
    worse: &mut bool,
    improved: impl FnOnce(f64) -> String,
    same: impl FnOnce() -> String,
) -> (String, Mark) {
    match compare_errors(&cfg.limits, before, after, band) {
        Outcome::Improved(pct) => (improved(pct), band.mark(after)),
        Outcome::AlreadyGood(Some(pct)) => (
            format!(
                "{} {}",
                fill(
                    &cfg.stat_word(id, "down"),
                    &[
                        ("pct", format!("{pct:.0}")),
                        ("before", shown.0),
                        ("after", shown.1)
                    ]
                ),
                cfg.word("already_within")
            ),
            Mark::Good,
        ),
        Outcome::AlreadyGood(None) => (cfg.word("already_good"), Mark::Good),
        Outcome::Worse => {
            *worse = true;
            (cfg.word("worse"), Mark::Bad)
        }
        Outcome::Same => (same(), band.mark(after)),
    }
}

/// An error on a line from 0 to a little past the larger reading or twice the tolerance.
fn scale(before: Option<f64>, after: Option<f64>, band: Band) -> Visual {
    let max = before
        .unwrap_or(0.0)
        .max(after.unwrap_or(0.0))
        .max(band.good * 2.0);
    Visual::Scale {
        before,
        after,
        unseen: band.unseen,
        max: (max * 1.15).ceil(),
    }
}

/// A stat with its words from `[stat.<id>]` and nothing measured yet.
fn stat(cfg: &Config, id: &str, line: String, mark: Mark) -> Stat {
    Stat {
        id: id.into(),
        label: cfg.stat_word(id, "label"),
        explain: cfg.stat_word(id, "explain"),
        before: None,
        after: None,
        line,
        mark,
        visual: Visual::None,
        fold: vec![],
    }
}

/// A brightness goal as it was set: 120, or 127.6 when it was matched to another screen.
pub fn goal_nits(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn f1(v: f64) -> String {
    format!("{v:.1}")
}

/// Everything the report needs about one screen.
pub struct Input<'a> {
    pub before: Option<&'a Analysis>,
    pub after: Option<&'a Analysis>,
    pub aim: &'a AimSpec,
    pub changes: &'a [Change],
    pub profile: Option<&'a str>,
    pub evenness: Option<&'a Summary>,
    pub gamut: Option<&'a crate::gamut::Config>,
}

pub fn build(cfg: &Config, inp: &Input) -> Page {
    let l = &cfg.limits;
    let aim = inp.aim;
    let goal_uv = uv_from_xy(aim.white_xy);
    let mut stats = vec![];
    let mut worse = false;
    let has_after = inp.after.is_some();

    // Colour accuracy, on the patches both runs measured.
    let shared: Option<Vec<Patch>> = inp.before.zip(inp.after).map(|(b, a)| {
        b.patches
            .iter()
            .filter(|p| a.patches.iter().any(|q| same_rgb(p, q)))
            .copied()
            .collect()
    });
    let acc_b = inp.before.and_then(|b| accuracy(b, aim, shared.as_deref()));
    let acc_a = inp.after.and_then(|a| accuracy(a, aim, shared.as_deref()));
    let score = |avg: f64| {
        (100.0 - cfg.score.points_per_unit * avg)
            .clamp(0.0, 100.0)
            .round() as u32
    };
    {
        let id = "accuracy";
        let band = Band {
            unseen: l.de_unseen,
            good: l.de_good,
        };
        let state = |avg: f64| {
            if avg <= l.de_unseen {
                cfg.stat_word(id, "good")
            } else if avg <= l.de_visible {
                cfg.stat_word(id, "fair")
            } else {
                cfg.stat_word(id, "off")
            }
        };
        let (line, mark) = match (acc_b, acc_a) {
            (Some((b, ..)), Some((a, ..))) => compared(
                cfg,
                id,
                (f1(b), f1(a)),
                b,
                a,
                band,
                &mut worse,
                |pct| {
                    fill(
                        &cfg.stat_word(id, "improved"),
                        &[
                            ("pct", format!("{pct:.0}")),
                            ("before", f1(b)),
                            ("after", f1(a)),
                        ],
                    )
                },
                || state(a),
            ),
            (Some((b, ..)), None) => (state(b), band.mark(b)),
            (None, Some((a, ..))) => (
                format!("{} ({})", state(a), cfg.word("not_measured_before")),
                band.mark(a),
            ),
            (None, None) => (cfg.word("not_measured"), Mark::Info),
        };
        // Runs with different patch sets are compared on what both read, which may be mostly greys.
        let line = match (acc_a, inp.after) {
            (Some((_, _, n)), Some(a)) if shared.is_some() && n < a.patches.len() => format!(
                "{line} {}",
                fill(&cfg.stat_word(id, "shared"), &[("n", n.to_string())])
            ),
            _ => line,
        };
        let mut fold = vec![];
        for (when, v) in [(cfg.word("before"), acc_b), (cfg.word("after"), acc_a)] {
            if let Some((avg, worst, n)) = v {
                fold.push((
                    format!("{} ({when})", cfg.stat_word(id, "fold_avg")),
                    format!("{avg:.2}"),
                ));
                fold.push((
                    format!("{} ({when})", cfg.stat_word(id, "fold_worst")),
                    format!("{worst:.2}"),
                ));
                fold.push((cfg.stat_word(id, "fold_patches"), n.to_string()));
            }
        }
        fold.dedup();
        let (b, a) = (acc_b.map(|v| v.0), acc_a.map(|v| v.0));
        stats.push(Stat {
            before: b.map(f1),
            after: a.map(f1),
            visual: scale(b, a, band),
            fold,
            ..stat(cfg, id, line, mark)
        });
    }

    // White.
    {
        let id = "white";
        let band = Band {
            unseen: l.duv_unseen,
            good: l.duv_good,
        };
        let d = |a: &Analysis| uv_distance(a.white_uv, goal_uv);
        let (b, a) = (inp.before.map(d), inp.after.map(d));
        let tint_of = |x: &Analysis| cfg.tint_word(tint(x.white_uv, goal_uv));
        let state = |x: &Analysis| {
            let key = if d(x) <= l.duv_unseen {
                "neutral"
            } else if d(x) <= l.duv_good {
                "tinted_slight"
            } else {
                "tinted"
            };
            fill(&cfg.stat_word(id, key), &[("tint", tint_of(x))])
        };
        let (line, mark) = match (inp.before, inp.after) {
            (Some(bx), Some(ax)) => compared(
                cfg,
                id,
                (format!("{:.0} K", bx.cct_k), format!("{:.0} K", ax.cct_k)),
                d(bx),
                d(ax),
                band,
                &mut worse,
                |pct| {
                    let key = if d(ax) <= l.duv_unseen {
                        "improved"
                    } else {
                        "improved_still"
                    };
                    fill(
                        &cfg.stat_word(id, key),
                        &[
                            ("pct", format!("{pct:.0}")),
                            ("tint", tint_of(bx)),
                            ("tint_after", tint_of(ax)),
                        ],
                    )
                },
                || state(ax),
            ),
            (Some(x), None) | (None, Some(x)) => (state(x), band.mark(d(x))),
            (None, None) => (cfg.word("not_measured"), Mark::Info),
        };
        let mut fold = vec![];
        for (when, x) in [
            (cfg.word("before"), inp.before),
            (cfg.word("after"), inp.after),
        ] {
            if let Some(x) = x {
                fold.push((
                    format!("{} ({when})", cfg.stat_word(id, "fold_duv")),
                    format!("{:.4}", d(x)),
                ));
                fold.push((
                    format!("{} ({when})", cfg.stat_word(id, "fold_cct")),
                    format!("{:.0} K", x.cct_k),
                ));
            }
        }
        let k = |x: &Analysis| format!("{:.0} K", x.cct_k);
        let milli = |v: f64| v * 1000.0;
        stats.push(Stat {
            before: inp.before.map(k),
            after: inp.after.map(k),
            visual: scale(
                b.map(milli),
                a.map(milli),
                Band {
                    unseen: milli(band.unseen),
                    good: milli(band.good),
                },
            ),
            fold,
            ..stat(cfg, id, line, mark)
        });
    }

    // Tone curve.
    {
        let id = "tone";
        let band = Band {
            unseen: l.tone_unseen,
            good: l.tone_good,
        };
        let curve = aim.curve();
        let t = |x: &Analysis| tone_avg(x, &curve, l.tone_from_pct);
        let (b, a) = (inp.before.and_then(t), inp.after.and_then(t));
        let was_key = |x: &Analysis| {
            let s = tone_signed(x, &curve, l.tone_from_pct);
            let avg = |lo: f64, hi: f64| {
                let v: Vec<f64> = s
                    .iter()
                    .filter(|(p, _)| *p >= lo && *p <= hi)
                    .map(|(_, e)| *e)
                    .collect();
                if v.is_empty() {
                    0.0
                } else {
                    v.iter().sum::<f64>() / v.len() as f64
                }
            };
            let (sh, mid) = (avg(0.0, 30.0), avg(40.0, 70.0));
            if sh.abs() >= mid.abs() {
                if sh > 0.0 {
                    "shadows_bright"
                } else {
                    "shadows_dark"
                }
            } else if mid > 0.0 {
                "mids_bright"
            } else {
                "mids_dark"
            }
        };
        let was = |x: &Analysis| cfg.stat_word(id, was_key(x));
        // One reading on its own is the screen now: present tense.
        let state = |x: &Analysis, v: f64| {
            if v <= l.tone_unseen {
                cfg.stat_word(id, "on_curve")
            } else {
                format!("{}.", cfg.stat_word(id, &format!("{}_now", was_key(x))))
            }
        };
        let (line, mark) = match (inp.before.zip(b), inp.after.zip(a)) {
            (Some((bx, bv)), Some((ax, av))) => compared(
                cfg,
                id,
                (f1(bv), f1(av)),
                bv,
                av,
                band,
                &mut worse,
                |pct| {
                    fill(
                        &cfg.stat_word(id, "improved"),
                        &[("pct", format!("{pct:.0}")), ("was", was(bx))],
                    )
                },
                || state(ax, av),
            ),
            (Some((x, v)), None) | (None, Some((x, v))) => (state(x, v), band.mark(v)),
            (None, None) => (cfg.word("not_measured"), Mark::Info),
        };
        let mut fold = vec![];
        for (when, x, v) in [
            (cfg.word("before"), inp.before, b),
            (cfg.word("after"), inp.after, a),
        ] {
            if let (Some(x), Some(v)) = (x, v) {
                fold.push((
                    format!("{} ({when})", cfg.stat_word(id, "fold_lstar")),
                    format!("{v:.2}"),
                ));
                fold.push((
                    format!("{} ({when})", cfg.stat_word(id, "fold_gamma")),
                    format!("{:.2}", x.gamma_avg),
                ));
            }
        }
        let goal_ramp = inp
            .after
            .or(inp.before)
            .map_or_else(Vec::new, |x| ramp_goal(aim, x));
        stats.push(Stat {
            before: b.map(f1),
            after: a.map(f1),
            visual: Visual::Ramp {
                goal: goal_ramp,
                before: inp.before.map(ramp_of),
                after: inp.after.map(ramp_of),
            },
            fold,
            ..stat(cfg, id, line, mark)
        });
    }

    // Brightness.
    {
        let id = "brightness";
        let (b, a) = (
            inp.before.map(|x| x.white_nits),
            inp.after.map(|x| x.white_nits),
        );
        let goal = aim.nits;
        let near = |v: f64, g: f64| ((v - g) / g * 100.0).abs() <= l.nits_pct_good;
        let n0 = |v: f64| format!("{v:.0}");
        let n1 = goal_nits;
        let latest = a.or(b);
        let (line, mark) = match (latest, goal) {
            (Some(v), Some(g)) if near(v, g) => match (b, a) {
                (Some(bv), Some(av)) if !near(bv, g) => (
                    fill(
                        &cfg.stat_word(id, "set"),
                        &[("before", n0(bv)), ("after", n0(av)), ("goal", n1(g))],
                    ),
                    Mark::Good,
                ),
                _ => (
                    fill(
                        &cfg.stat_word(id, "on_goal"),
                        &[("after", n0(v)), ("goal", n1(g))],
                    ),
                    Mark::Good,
                ),
            },
            (Some(v), Some(g)) if has_after && v < g => (
                fill(
                    &cfg.stat_word(id, "short"),
                    &[("after", n0(v)), ("goal", n1(g))],
                ),
                Mark::Fair,
            ),
            (Some(v), Some(g)) => (
                fill(
                    &cfg.stat_word(id, "off_goal"),
                    &[("after", n0(v)), ("goal", n1(g))],
                ),
                Mark::Fair,
            ),
            (Some(v), None) => (format!("{} cd/m2.", n0(v)), Mark::Info),
            (None, _) => (cfg.word("not_measured"), Mark::Info),
        };
        stats.push(Stat {
            before: b.map(|v| format!("{v:.0} cd/m2")),
            after: a.map(|v| format!("{v:.0} cd/m2")),
            visual: Visual::Bars {
                before: b,
                after: a,
                goal,
            },
            fold: goal
                .map(|g| vec![(cfg.word("goal"), format!("{} cd/m2", goal_nits(g)))])
                .unwrap_or_default(),
            ..stat(cfg, id, line, mark)
        });
    }

    // Black and contrast.
    let latest = inp.after.or(inp.before);
    let lcd = latest.is_some_and(|x| x.contrast.is_some());
    {
        let id = "contrast";
        let words = |x: &Analysis| match x.contrast {
            None => cfg.stat_word(id, "oled"),
            Some(c) => fill(
                &cfg.stat_word(id, "lcd"),
                &[
                    ("black", format!("{:.3}", x.black_nits)),
                    ("contrast", format!("{c:.0}")),
                    (
                        "kind",
                        cfg.stat_word(
                            id,
                            if c >= l.contrast_normal_min {
                                "lcd_normal"
                            } else {
                                "lcd_low"
                            },
                        ),
                    ),
                ],
            ),
        };
        let line = match (inp.before, inp.after) {
            (Some(bx), Some(ax)) => match (bx.contrast, ax.contrast) {
                (Some(cb), Some(ca)) if ca < cb * 0.9 && ax.white_nits < bx.white_nits => fill(
                    &cfg.stat_word(id, "lower"),
                    &[("black", format!("{:.3}", ax.black_nits))],
                ),
                (None, None) => cfg.stat_word(id, "oled"),
                _ => words(ax),
            },
            (Some(x), None) | (None, Some(x)) => words(x),
            (None, None) => cfg.word("not_measured"),
        };
        let c = |x: &Analysis| {
            x.contrast
                .map_or_else(|| cfg.word("perfect_black"), |c| format!("{c:.0}:1"))
        };
        let mut fold = vec![];
        for (when, x) in [
            (cfg.word("before"), inp.before),
            (cfg.word("after"), inp.after),
        ] {
            if let Some(x) = x {
                fold.push((
                    format!("Black ({when})"),
                    format!("{:.3} cd/m2", x.black_nits),
                ));
            }
        }
        stats.push(Stat {
            before: inp.before.map(c),
            after: inp.after.map(c),
            fold,
            ..stat(cfg, id, line, Mark::Info)
        });
    }

    // Colour range: from the latest reading with primaries.
    let prim = [inp.after, inp.before]
        .into_iter()
        .flatten()
        .find_map(|x| x.primaries.map(|p| (p, x.white_uv)));
    let mut srgb_cov = None;
    if let (Some((p, wuv)), Some(g)) = (prim, inp.gamut) {
        let id = "range";
        let srgb_of = |cov: &[crate::gamut::Coverage]| {
            cov.iter().find(|c| c.id == "srgb").map(|c| c.covered_pct)
        };
        let cov = crate::gamut::coverage(g, p);
        let pct = |sid: &str| {
            cov.iter()
                .find(|c| c.id == sid)
                .map(|c| format!("{:.0}", c.covered_pct))
        };
        srgb_cov = srgb_of(&cov);
        // A different colour range before and after means a colour space setting changed, not the calibration.
        let srgb_before = inp
            .before
            .filter(|_| has_after)
            .and_then(|x| x.primaries)
            .and_then(|bp| srgb_of(&crate::gamut::coverage(g, bp)));
        let changed = srgb_before
            .zip(srgb_cov)
            .filter(|(b, a)| (b - a).abs() > l.range_changed_pct);
        let line = match (changed, pct("srgb"), pct("p3")) {
            (Some((b, a)), _, _) => fill(
                &cfg.stat_word(id, "changed"),
                &[("before", format!("{b:.0}")), ("after", format!("{a:.0}"))],
            ),
            (None, Some(s), Some(p3)) if has_after => {
                fill(&cfg.stat_word(id, "line"), &[("srgb", s), ("p3", p3)])
            }
            (None, Some(s), Some(p3)) => {
                fill(&cfg.stat_word(id, "line_now"), &[("srgb", s), ("p3", p3)])
            }
            (None, Some(s), None) => fill(&cfg.stat_word(id, "line_srgb"), &[("srgb", s)]),
            _ => cfg.word("not_measured"),
        };
        let fold = cov
            .iter()
            .map(|c| {
                (
                    format!("{} covered", c.label),
                    format!("{:.1}% (size {:.0}%)", c.covered_pct, c.size_pct),
                )
            })
            .collect();
        let now = pct("srgb").map(|s| format!("{s}% sRGB"));
        let (before, after) = if has_after {
            (srgb_before.map(|b| format!("{b:.0}% sRGB")), now)
        } else {
            (now, None)
        };
        stats.push(Stat {
            before,
            after,
            visual: Visual::Gamut {
                primaries: p,
                white_uv: wuv,
            },
            fold,
            ..stat(cfg, id, line, Mark::Info)
        });
    }

    if let Some(e) = inp.evenness {
        let id = "evenness";
        let (line, mark) = if e.pass {
            (cfg.stat_word(id, "good"), Mark::Good)
        } else {
            let pct = format!("{:.0}", e.worst_lum_pct);
            (
                fill(&cfg.stat_word(id, "uneven"), &[("pct", pct)]),
                Mark::Fair,
            )
        };
        stats.push(Stat {
            after: Some(format!("{:.0}%", e.worst_lum_pct)),
            fold: vec![(
                "Worst colour difference".into(),
                format!("{:.4}", e.worst_duv),
            )],
            ..stat(cfg, id, line, mark)
        });
    }

    // What we did, from the change log, and the profile.
    let mut did: Vec<String> = inp
        .changes
        .iter()
        .filter_map(|c| {
            let what = c.what.to_lowercase();
            let rule = cfg.did.iter().find(|r| what.contains(&r.needle))?;
            let nums = c
                .old
                .trim()
                .parse::<f64>()
                .ok()
                .zip(c.new.trim().parse::<f64>().ok());
            let t = match nums {
                Some((o, n)) if n < o => rule.down.as_ref().or(rule.set.as_ref()),
                Some((o, n)) if n > o => rule.up.as_ref().or(rule.set.as_ref()),
                _ => rule.set.as_ref().or(rule.down.as_ref()),
            }?;
            Some(fill(
                t,
                &[
                    ("what", c.what.clone()),
                    ("old", c.old.clone()),
                    ("new", c.new.clone()),
                ],
            ))
        })
        .collect();
    if let (Some(p), Some(t)) = (inp.profile, cfg.did_extra.get("profile")) {
        did.push(fill(t, &[("name", p.to_string())]));
    }

    let mut cannot = vec![];
    if lcd && let Some(t) = cfg.cannot.get("black_lcd") {
        cannot.push(t.clone());
    }
    if let (Some(s), Some(t)) = (srgb_cov, cfg.cannot.get("range"))
        && s < l.range_short_pct
    {
        cannot.push(fill(t, &[("srgb", format!("{s:.0}"))]));
    }
    if has_after
        && let (Some(a), Some(g), Some(t)) = (inp.after, aim.nits, cfg.cannot.get("brightness"))
        && a.white_nits < g * (1.0 - l.nits_pct_good / 100.0)
    {
        cannot.push(fill(t, &[("goal", goal_nits(g))]));
    }

    let (sb, sa) = (acc_b.map(|v| score(v.0)), acc_a.map(|v| score(v.0)));
    let band = |s: u32| {
        let s = f64::from(s);
        if s >= cfg.score.good {
            "good"
        } else if s >= cfg.score.fair {
            "fair"
        } else {
            "off"
        }
    };
    let h = |k: &str| cfg.headline.get(k).cloned().unwrap_or_default();
    let headline = match (sb, sa) {
        _ if worse => h("worse"),
        (Some(b), Some(a)) => match (band(b), band(a)) {
            ("good", "good") => h("kept"),
            ("fair", "good") => h("polished"),
            (_, "good") => h("fixed"),
            _ => h("better"),
        },
        (Some(s), None) | (None, Some(s)) => h(&format!("only_{}", band(s))),
        (None, None) => String::new(),
    };
    let score_band = sa
        .or(sb)
        .map(|s| cfg.word(&format!("band_{}", band(s))))
        .unwrap_or_default();
    Page {
        has_after,
        headline,
        score_before: sb,
        score_after: sa,
        score_band,
        score_explain: cfg.score.explain.clone(),
        stats,
        did,
        cannot,
        worse,
    }
}
