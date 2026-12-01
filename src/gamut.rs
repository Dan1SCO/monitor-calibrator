//! The gamut chart of the report: CIE 1976 u'v' with the standards' triangles and the screen's measured one, and how much
//! of each standard the screen covers. The locus and the standards are in `data/gamut.toml`.

use crate::{data::read_toml, paths, solve::uv_from_xy};
use anyhow::Result;
use serde::Deserialize;
use std::fmt::Write;

#[derive(Debug, Clone, Deserialize)]
pub struct Standard {
    pub id: String,
    pub label: String,
    /// Red, green, blue as CIE 1931 xy.
    pub primaries: [[f64; 2]; 3],
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub report: Vec<String>,
    /// Wavelength, x, y.
    pub locus: Vec<[f64; 3]>,
    pub standard: Vec<Standard>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("gamut.toml"))
}

/// Read once for the window, which draws the finish screen every frame.
pub fn shared() -> Option<&'static Config> {
    static CFG: std::sync::OnceLock<Option<Config>> = std::sync::OnceLock::new();
    CFG.get_or_init(|| config().ok()).as_ref()
}

/// How a screen's colour range sits against one standard.
#[derive(Debug, Clone)]
pub struct Coverage {
    pub id: String,
    pub label: String,
    /// The share of the standard's triangle the screen can show (the overlap over the standard's area), in percent.
    pub covered_pct: f64,
    /// The screen's triangle over the standard's (a screen can be bigger and still miss a corner), in percent.
    pub size_pct: f64,
}

fn tri(xy: [[f64; 2]; 3]) -> Vec<[f64; 2]> {
    xy.iter().map(|p| uv_from_xy(*p)).collect()
}

/// Twice the signed area of a polygon (positive when counter-clockwise).
fn area2(p: &[[f64; 2]]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

fn ccw(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if area2(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// Clip a polygon by a convex counter-clockwise one (Sutherland-Hodgman).
fn clip(subject: &[[f64; 2]], by: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = subject.to_vec();
    for i in 0..by.len() {
        let (a, b) = (by[i], by[(i + 1) % by.len()]);
        let side = |p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

/// The coverage of each standard the report names, in u'v'.
pub fn coverage(cfg: &Config, measured: [[f64; 2]; 3]) -> Vec<Coverage> {
    let m = ccw(tri(measured));
    cfg.report
        .iter()
        .filter_map(|id| cfg.standard.iter().find(|s| s.id == *id))
        .map(|s| {
            let st = ccw(tri(s.primaries));
            let both = clip(&m, &st);
            let (a_both, a_st, a_m) = (area2(&both).abs() / 2.0, area2(&st) / 2.0, area2(&m) / 2.0);
            Coverage {
                id: s.id.clone(),
                label: s.label.clone(),
                covered_pct: 100.0 * a_both / a_st,
                size_pct: 100.0 * a_m / a_st,
            }
        })
        .collect()
}

// The picture.

const W: f64 = 300.0;
const H: f64 = 280.0;
const U_MAX: f64 = 0.64;
const V_MAX: f64 = 0.60;

fn px(p: [f64; 2]) -> (f64, f64) {
    (
        8.0 + p[0] / U_MAX * (W - 16.0),
        H - 8.0 - p[1] / V_MAX * (H - 16.0),
    )
}

fn path(points: &[[f64; 2]], close: bool) -> String {
    let mut s = String::new();
    for (i, p) in points.iter().enumerate() {
        let (x, y) = px(*p);
        let _ = write!(s, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
    }
    if close {
        s.push('Z');
    }
    s
}

/// The chart as an inline picture. `white_uv` is where the screen's white sits.
pub fn svg(cfg: &Config, measured: Option<[[f64; 2]; 3]>, white_uv: [f64; 2]) -> String {
    let locus: Vec<[f64; 2]> = cfg.locus.iter().map(|l| uv_from_xy([l[1], l[2]])).collect();
    let mut s = format!(
        r#"<svg class="gamut" viewBox="0 0 {W} {H}" role="img" aria-label="The colours the screen can show, against sRGB and Display P3">"#
    );
    let _ = write!(s, r#"<path d="{}" class="locus"/>"#, path(&locus, true));
    for (i, st) in cfg.standard.iter().enumerate() {
        let _ = write!(
            s,
            r#"<path d="{}" class="std std{i}"/>"#,
            path(&tri(st.primaries), true)
        );
    }
    if let Some(m) = measured {
        let _ = write!(s, r#"<path d="{}" class="meas"/>"#, path(&tri(m), true));
    }
    let (x, y) = px(white_uv);
    let _ = write!(s, r#"<circle cx="{x:.1}" cy="{y:.1}" r="3" class="wp"/>"#);
    s.push_str("</svg>");
    s
}

/// The whole section: the picture, a key, and the coverage in words. `None` when the primaries were not measured.
pub fn section(
    cfg: &Config,
    measured: Option<[[f64; 2]; 3]>,
    white_uv: [f64; 2],
) -> Option<String> {
    let m = measured?;
    let mut s = String::from("<h3>Colour range</h3>");
    s.push_str(&svg(cfg, Some(m), white_uv));
    s.push_str("<ul class=\"key\"><li><span class=\"sw meas\"></span>This screen</li>");
    for (i, st) in cfg.standard.iter().enumerate() {
        let _ = write!(s, "<li><span class=\"sw std{i}\"></span>{}</li>", st.label);
    }
    s.push_str("</ul><dl>");
    for c in coverage(cfg, m) {
        let _ = write!(
            s,
            "<div class=\"row\"><dt>{} covered</dt><dd>{:.0} % (screen is {:.0} % of its size)</dd></div>",
            c.label, c.covered_pct, c.size_pct
        );
    }
    s.push_str("</dl><p class=\"muted\">The curved line is every colour the eye can see. The triangles are what each standard asks for; the filled one is what this screen showed.</p>");
    Some(s)
}
