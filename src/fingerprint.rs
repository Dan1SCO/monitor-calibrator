//! Menu-only settings (colour space, automatic dimming, tone, white, peak, brightness limiting) read by measuring, on any
//! brand. Writes nothing to the screen; thresholds are in `data/fingerprint.toml`.

use crate::{
    analyse::SRGB_PRIMARIES,
    data::{MonitorFile, Texts, read_toml},
    display::Display,
    jobs::{self, Emit, Event, Unit},
    paths,
};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Deserialize)]
pub struct Change {
    pub gamma: f64,
    pub white_k: f64,
    pub white_nits_percent: f64,
    pub window_ratio: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub transport: String,
    pub min_white_nits: f64,
    pub colour_tolerance: f64,
    pub dimming_ratio: f64,
    pub window_percent: f64,
    pub argyll_default_width: f64,
    pub p3_primaries: [[f64; 2]; 3],
    pub change: Change,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("fingerprint.toml"))
}

impl Config {
    /// The `-P` scale of the small white window.
    pub fn window_scale(&self) -> f64 {
        (self.window_percent / 100.0).sqrt() / self.argyll_default_width
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColourSpace {
    Srgb,
    P3,
    Native,
    Other,
}

impl ColourSpace {
    fn key(self) -> &'static str {
        match self {
            ColourSpace::Srgb => "fp_colour_srgb",
            ColourSpace::P3 => "fp_colour_p3",
            ColourSpace::Native => "fp_colour_native",
            ColourSpace::Other => "fp_colour_other",
        }
    }
}

/// Black centre patch with a black surround, and with a white one.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Dimming {
    pub black_dark: f64,
    pub black_bright: f64,
    pub on: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fingerprint {
    pub taken: String,
    pub colour_space: ColourSpace,
    pub primaries: Option<[[f64; 2]; 3]>,
    /// None on a self-emissive screen, where the surround cannot change the black.
    pub dimming: Option<Dimming>,
    pub gamma: f64,
    pub white_k: f64,
    pub white_nits: f64,
    /// Small-window white over full-field white: below 1 the screen limits brightness on large bright areas.
    pub window_ratio: f64,
}

/// What the screen's data says, for classifying and for the advice in a lost setting.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    pub native: Option<[[f64; 2]; 3]>,
    pub self_emissive: bool,
    /// The menu path to the sRGB colour mode, from the library.
    pub srgb_mode: Option<String>,
    /// The menu path to the local dimming or variable backlight switch, from the library.
    pub dimming_path: Option<String>,
}

impl Hints {
    pub fn of(d: &Display, m: Option<&MonitorFile>) -> Hints {
        Hints {
            native: d.edid.as_ref().map(|e| e.primaries),
            self_emissive: m.is_some_and(|m| m.traps.oled_dims_static),
            srgb_mode: m.and_then(|m| m.srgb_mode.clone()),
            dimming_path: m.and_then(|m| {
                m.measure_off
                    .iter()
                    .find(|f| {
                        let t = f.feature.to_lowercase();
                        t.contains("dimming") || t.contains("backlight")
                    })
                    .and_then(|f| f.osd_path.clone())
            }),
        }
    }
}

fn distance(a: &[[f64; 2]; 3], b: &[[f64; 2]; 3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(p, q)| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt())
        .fold(0.0, f64::max)
}

pub fn classify(
    cfg: &Config,
    measured: &[[f64; 2]; 3],
    native: Option<&[[f64; 2]; 3]>,
) -> ColourSpace {
    let mut candidates = vec![
        (ColourSpace::Srgb, SRGB_PRIMARIES),
        (ColourSpace::P3, cfg.p3_primaries),
    ];
    if let Some(n) = native {
        candidates.push((ColourSpace::Native, *n));
    }
    candidates
        .into_iter()
        .map(|(c, p)| (c, distance(measured, &p)))
        .filter(|(_, d)| *d <= cfg.colour_tolerance)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(ColourSpace::Other, |(c, _)| c)
}

fn surround(u: &Unit, emit: &Emit, on: bool) {
    emit(Event::Surround { idx: u.idx, on });
}

/// Measure the screen the colorimeter is on. Stops with a plain reason when white is too dim to be this screen.
pub fn measure(
    u: &Unit,
    cfg: &Config,
    hints: &Hints,
    cancel: &AtomicBool,
    emit: &Emit,
) -> Result<Fingerprint> {
    let (_, a) = jobs::read_quick(u, false, cancel, emit)?;
    if a.white_nits < cfg.min_white_nits {
        bail!(
            "white reads only {:.0} cd/m2, so the colorimeter is not on this screen. Put it flat on the screen and try again",
            a.white_nits
        );
    }
    let window = jobs::read_white_window(u, cfg.window_scale(), cancel)?;
    let dimming = if hints.self_emissive {
        None
    } else {
        let dark = jobs::read_black(u, true, cancel)?;
        surround(u, emit, true);
        let bright = jobs::read_black(u, false, cancel);
        surround(u, emit, false);
        let bright = bright?;
        Some(Dimming {
            black_dark: dark,
            black_bright: bright,
            on: bright > dark.max(f64::EPSILON) * cfg.dimming_ratio,
        })
    };
    let colour_space = a.primaries.as_ref().map_or(ColourSpace::Other, |p| {
        classify(cfg, p, hints.native.as_ref())
    });
    Ok(Fingerprint {
        taken: crate::changes::now_text(),
        colour_space,
        primaries: a.primaries,
        dimming,
        gamma: a.gamma_avg,
        white_k: a.cct_k,
        white_nits: a.white_nits,
        window_ratio: window / a.white_nits,
    })
}

/// A setting that is not what it was.
#[derive(Debug, Clone)]
pub struct LostSetting {
    pub key: &'static str,
    pub label: String,
    /// One plain sentence, with where to set it back in the menu when the data knows.
    pub sentence: String,
}

impl Fingerprint {
    /// (label, value, sentence) per setting, in plain words.
    pub fn plain_lines(&self, t: &Texts) -> Vec<(String, String, String)> {
        let mut out = vec![(
            t.get("fp_label_colour_space"),
            t.get(self.colour_space.key()),
            t.get(&format!("{}_why", self.colour_space.key())),
        )];
        out.push(match self.dimming {
            Some(d) => (
                t.get("fp_label_dimming"),
                t.get(if d.on {
                    "fp_dimming_on"
                } else {
                    "fp_dimming_off"
                }),
                t.fmt(
                    "fp_dimming_why",
                    &[
                        ("dark", format!("{:.3}", d.black_dark)),
                        ("bright", format!("{:.3}", d.black_bright)),
                    ],
                ),
            ),
            None => (
                t.get("fp_label_dimming"),
                t.get("fp_dimming_skipped"),
                t.get("fp_dimming_skipped_why"),
            ),
        });
        out.push((
            t.get("fp_label_gamma"),
            format!("{:.2}", self.gamma),
            t.get("fp_gamma_why"),
        ));
        out.push((
            t.get("fp_label_white"),
            format!("{:.0} K", self.white_k),
            t.get("fp_white_why"),
        ));
        out.push((
            t.get("fp_label_peak"),
            format!("{:.0} cd/m2", self.white_nits),
            t.get("fp_peak_why"),
        ));
        out.push((
            t.get("fp_label_window"),
            format!("{:.0}%", self.window_ratio * 100.0),
            t.get("fp_window_why"),
        ));
        out
    }
}

/// What changed from `old` to `new`, each in plain words.
pub fn diff(
    cfg: &Config,
    old: &Fingerprint,
    new: &Fingerprint,
    hints: &Hints,
    t: &Texts,
) -> Vec<LostSetting> {
    let mut out = Vec::new();
    if old.colour_space != new.colour_space {
        let how = match &hints.srgb_mode {
            Some(p) if old.colour_space == ColourSpace::Srgb => {
                t.fmt("fp_how_path", &[("path", p.clone())])
            }
            _ => t.get("fp_how_menu"),
        };
        out.push(LostSetting {
            key: "colour_space",
            label: t.get("fp_label_colour_space"),
            sentence: t.fmt(
                "fp_lost_colour_space",
                &[("now", t.get(new.colour_space.key())), ("how", how)],
            ),
        });
    }
    if let (Some(a), Some(b)) = (old.dimming, new.dimming)
        && a.on != b.on
    {
        let how = hints.dimming_path.as_ref().map_or_else(
            || t.get("fp_how_menu"),
            |p| t.fmt("fp_how_path", &[("path", p.clone())]),
        );
        out.push(LostSetting {
            key: "dimming",
            label: t.get("fp_label_dimming"),
            sentence: t.fmt(
                if b.on {
                    "fp_lost_dimming_on"
                } else {
                    "fp_lost_dimming_off"
                },
                &[("how", how)],
            ),
        });
    }
    let moved = |key: &'static str, label: &str, was: String, now: String| LostSetting {
        key,
        label: t.get(label),
        sentence: t.fmt(
            "fp_lost_moved",
            &[("label", t.get(label)), ("was", was), ("now", now)],
        ),
    };
    if (old.gamma - new.gamma).abs() > cfg.change.gamma {
        out.push(moved(
            "gamma",
            "fp_label_gamma",
            format!("{:.2}", old.gamma),
            format!("{:.2}", new.gamma),
        ));
    }
    if (old.white_k - new.white_k).abs() > cfg.change.white_k {
        out.push(moved(
            "white",
            "fp_label_white",
            format!("{:.0} K", old.white_k),
            format!("{:.0} K", new.white_k),
        ));
    }
    if (new.white_nits / old.white_nits - 1.0).abs() * 100.0 > cfg.change.white_nits_percent {
        out.push(moved(
            "peak",
            "fp_label_peak",
            format!("{:.0}", old.white_nits),
            format!("{:.0}", new.white_nits),
        ));
    }
    if (old.window_ratio - new.window_ratio).abs() > cfg.change.window_ratio {
        out.push(moved(
            "window",
            "fp_label_window",
            format!("{:.0}%", old.window_ratio * 100.0),
            format!("{:.0}%", new.window_ratio * 100.0),
        ));
    }
    out
}

/// What a fingerprint job returns.
#[derive(Debug, Clone)]
pub struct Done {
    pub key: String,
    pub name: String,
    pub fingerprint: Fingerprint,
    /// Set when it was compared with an earlier one.
    pub lost: Option<Vec<LostSetting>>,
}
