//! The live white-balance meter's advice, the HDMI range check and the 4:4:4 verdict. Pure functions of readings and of
//! the numbers in `data/patterns.toml`; nothing here talks to a screen or a TV.

use super::config::{Bands, Meter, Patterns, RangeCfg};
use crate::{argyll::Curve, solve::D65_UV, solve::uv, validate::expected_relative};
use serde::{Deserialize, Serialize};

/// Linear Rec. 709 (and sRGB) from XYZ.
const XYZ_TO_RGB: [f64; 9] = [
    3.2404542, -1.5371385, -0.4985314, -0.9692660, 1.8760108, 0.0415560, 0.0556434, -0.2040259,
    1.0572252,
];

pub fn rgb_of(xyz: [f64; 3]) -> [f64; 3] {
    let m = XYZ_TO_RGB;
    [
        m[0] * xyz[0] + m[1] * xyz[1] + m[2] * xyz[2],
        m[3] * xyz[0] + m[4] * xyz[1] + m[5] * xyz[2],
        m[6] * xyz[0] + m[7] * xyz[1] + m[8] * xyz[2],
    ]
}

/// XYZ from a luminance and a chromaticity.
pub fn xyz_of(xy: [f64; 2], y: f64) -> [f64; 3] {
    [xy[0] * y / xy[1], y, (1.0 - xy[0] - xy[1]) * y / xy[1]]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    Red,
    Green,
    Blue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir {
    /// The channel is too weak: raise it.
    Up,
    /// Too strong: lower it.
    Down,
    /// Right.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Right,
    Little,
    Some,
    Lot,
}

impl Size {
    /// The text key that says it in plain words.
    pub fn key(self) -> &'static str {
        match self {
            Size::Right => "tv_size_right",
            Size::Little => "tv_size_little",
            Size::Some => "tv_size_some",
            Size::Lot => "tv_size_lot",
        }
    }
}

fn size_of(pct: f64, b: &Bands) -> Size {
    let a = pct.abs();
    if a <= b.right {
        Size::Right
    } else if a <= b.little {
        Size::Little
    } else if a <= b.some {
        Size::Some
    } else {
        Size::Lot
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Arrow {
    pub channel: Channel,
    pub dir: Dir,
    pub size: Size,
    /// Percent the channel is above (+) or below (-) green in linear light (green itself is always 0).
    pub pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Light {
    Right,
    TooBright,
    TooDark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Advice {
    pub ire: f64,
    pub arrows: [Arrow; 3],
    pub light: Light,
    /// Luminance against what the target curve gives at this step, percent.
    pub light_pct: f64,
    /// u'v' distance of this step from D65.
    pub duv: f64,
    /// Every channel is right (the luminance is a separate arrow: it follows the gamma and brightness controls).
    pub colour_right: bool,
}

/// What a reading of a grey step says about the white balance. `curve` is the target's own tone curve and `white` and
/// `black` the luminance of the 100% and 0% steps (cd/m2), for the brightness arrow.
pub fn advise(m: &Meter, xyz: [f64; 3], ire: f64, curve: &Curve, white: f64, black: f64) -> Advice {
    let rgb = rgb_of(xyz);
    // Red and blue are judged against green, the channel a TV's menu leaves alone: a neutral grey has all three equal in
    // linear light. Green's own arrow is always "leave it"; brightness is the separate arrow below.
    let g = rgb[1].max(1e-9);
    let ch = |c: Channel, v: f64| {
        let pct = if c == Channel::Green {
            0.0
        } else {
            (v / g - 1.0) * 100.0
        };
        let size = size_of(pct, &m.bands);
        Arrow {
            channel: c,
            dir: if size == Size::Right {
                Dir::Hold
            } else if pct > 0.0 {
                Dir::Down
            } else {
                Dir::Up
            },
            size,
            pct,
        }
    };
    let arrows = [
        ch(Channel::Red, rgb[0]),
        ch(Channel::Green, rgb[1]),
        ch(Channel::Blue, rgb[2]),
    ];
    let p = (ire / 100.0).clamp(0.0, 1.0);
    let expected = black + (white - black) * expected_relative(curve, p, white, black);
    let light_pct = if expected > 0.0 {
        (xyz[1] / expected - 1.0) * 100.0
    } else {
        0.0
    };
    let light = if light_pct.abs() <= m.luminance_pct {
        Light::Right
    } else if light_pct > 0.0 {
        Light::TooBright
    } else {
        Light::TooDark
    };
    let c = uv(xyz);
    let duv = ((c[0] - D65_UV[0]).powi(2) + (c[1] - D65_UV[1]).powi(2)).sqrt();
    Advice {
        ire,
        colour_right: arrows.iter().all(|a| a.size == Size::Right),
        arrows,
        light,
        light_pct,
        duv,
    }
}

// ---- which control of the TV's menu a step belongs to ----------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    /// The two-point menu's dark end.
    Offset,
    /// The two-point menu's bright end.
    Gain,
    /// One point of a 10 or 20 point menu (percent).
    Point(f64),
}

/// The control of a menu that a grey step is adjusted with. `points` is the menu's own list of steps.
pub fn control_for(menu_id: &str, points: &[f64], ire: f64) -> Control {
    if menu_id == "two_point" {
        let hi = points.iter().copied().fold(f64::MIN, f64::max);
        if (ire - hi).abs() < 0.5 {
            Control::Gain
        } else {
            Control::Offset
        }
    } else {
        Control::Point(ire)
    }
}

// ---- HDMI range ----------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    /// Steps near black stay apart and black is dark: the computer and the TV agree.
    Agrees,
    /// Steps below 16 run together: the TV expects video range but the computer sends full range.
    Crushed,
    /// Black is raised: the computer sends video range but the TV expects full range.
    Lifted,
    /// Not enough readings to tell.
    Unknown,
}

/// Readings of the full-range codes `cfg.codes` (code, cd/m2).
pub fn range_verdict(cfg: &RangeCfg, readings: &[(u32, f64)]) -> Range {
    let at = |c: u32| readings.iter().find(|r| r.0 == c).map(|r| r.1);
    let (Some(l0), Some(l16), Some(l32), Some(lw)) = (
        at(0),
        at(16),
        at(32),
        readings.iter().map(|r| r.1).reduce(f64::max),
    ) else {
        return Range::Unknown;
    };
    if lw <= 0.0 {
        return Range::Unknown;
    }
    if l0 > lw * cfg.lift_share {
        return Range::Lifted;
    }
    // A full-range TV with a 2.4 curve adds about a fifth of the step from 0 to 32 by code 16; a TV that expects video
    // range adds nothing below 16, so code 16 sits on black while code 32 is already above it.
    let step = (l32 - l0).max(1e-9);
    let below = (l16 - l0).max(0.0);
    if below / step < cfg.crush_share {
        Range::Crushed
    } else {
        Range::Agrees
    }
}

impl Range {
    pub fn key(self) -> &'static str {
        match self {
            Range::Agrees => "tv_range_agrees",
            Range::Crushed => "tv_range_crushed",
            Range::Lifted => "tv_range_lifted",
            Range::Unknown => "tv_range_unknown",
        }
    }
}

/// The patterns file's menus with their grey steps, in the order of the file's ids.
pub fn menus(p: &Patterns) -> Vec<(String, String, Vec<f64>)> {
    let mut v: Vec<_> = p
        .menu
        .iter()
        .map(|(id, m)| (id.clone(), m.name.clone(), m.points.clone()))
        .collect();
    v.sort_by_key(|m| m.2.len());
    v
}
