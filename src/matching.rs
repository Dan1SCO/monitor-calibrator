//! Matching screens to each other: what a screen can match of a reference (white, tone, brightness, colour range) and
//! which screen is the most accurate. Both read measured values only; the words come from `data/ui/en.toml` and the
//! weights and limits from `data/matching.toml`.

use crate::{analyse::Analysis, data::KnownModel, data::read_toml, paths};
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ScoreWeights {
    pub white: f64,
    pub tone: f64,
    pub contrast: f64,
    pub range: f64,
    pub evenness: f64,
    pub worst_duv: f64,
    pub worst_gamma_error: f64,
    pub known_weight: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MatchLimits {
    pub brightness_share: f64,
    pub range_share: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToneLimit {
    #[serde(default)]
    pub slug_prefix: Option<String>,
    #[serde(default)]
    pub mac_only: bool,
    #[serde(default)]
    pub fixed_gamma: Option<f64>,
    #[serde(default)]
    pub min_gamma: Option<f64>,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub score: ScoreWeights,
    pub limits: MatchLimits,
    #[serde(default)]
    pub tone_limit: Vec<ToneLimit>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("matching.toml"))
}

/// The numbers of the screen being matched to.
#[derive(Debug, Clone, Copy)]
pub struct Goal {
    pub white_nits: f64,
    /// Colour range, percent of sRGB.
    pub range_pct: Option<f64>,
    /// The gamma it wants (2.2 for the sRGB curve).
    pub gamma: f64,
}

/// One line of "What can be matched".
#[derive(Debug, Clone)]
pub struct Match {
    /// `white`, `tone`, `brightness` or `range`; the texts are `match_<what>_<ok|no>`.
    pub what: &'static str,
    pub ok: bool,
    /// Numbers for the text: (name, value).
    pub vars: Vec<(&'static str, String)>,
    /// A text key that replaces `match_<what>_<ok|no>`, for a limit with its own words.
    pub note: Option<String>,
}

/// The screen being matched: how much light it can give, its colour range, and what it is (for what it cannot do).
#[derive(Debug, Clone)]
pub struct Candidate<'a> {
    pub max_nits: f64,
    pub range_pct: Option<f64>,
    /// Library id of the screen's model.
    pub slug: Option<&'a str>,
    /// A Mac's own screen (macOS converts tagged content to the sRGB curve).
    pub mac: bool,
}

/// What `cand` can match of `goal`.
pub fn feasible(cfg: &Config, goal: Goal, cand: &Candidate) -> Vec<Match> {
    let mut rows = vec![Match {
        what: "white",
        ok: true,
        vars: vec![],
        note: None,
    }];
    let tone = cfg.tone_limit.iter().find(|t| {
        (t.mac_only && cand.mac
            || t.slug_prefix
                .as_deref()
                .zip(cand.slug)
                .is_some_and(|(p, s)| s.starts_with(p)))
            && (t.fixed_gamma.is_some_and(|g| (goal.gamma - g).abs() > 0.05)
                || t.min_gamma.is_some_and(|g| goal.gamma >= g))
    });
    rows.push(match tone {
        Some(t) => Match {
            what: "tone",
            ok: false,
            vars: vec![
                ("goal", format!("{:.1}", goal.gamma)),
                ("gamma", format!("{:.1}", t.fixed_gamma.unwrap_or(2.2))),
            ],
            note: Some(t.note.clone()),
        },
        None => Match {
            what: "tone",
            ok: true,
            vars: vec![],
            note: None,
        },
    });
    rows.push(Match {
        what: "brightness",
        ok: cand.max_nits >= goal.white_nits * cfg.limits.brightness_share,
        vars: vec![
            ("reach", format!("{:.0}", cand.max_nits)),
            ("goal", format!("{:.0}", goal.white_nits)),
        ],
        note: None,
    });
    if let (Some(r), Some(d)) = (goal.range_pct, cand.range_pct) {
        rows.push(Match {
            what: "range",
            ok: d >= r * cfg.limits.range_share,
            vars: vec![],
            note: None,
        });
    }
    rows
}

/// The reasons behind a score: a text key and the numbers for it.
pub type Why = Vec<(&'static str, Vec<(&'static str, String)>)>;

/// A score from 0 to 1 and the reasons behind it. `evenness` is the evenness check's score when it was measured;
/// `target_gamma` is the curve the screen is judged against.
pub fn score(
    cfg: &Config,
    a: &Analysis,
    known: Option<&KnownModel>,
    evenness: Option<f64>,
    target_gamma: f64,
) -> (f64, Why) {
    let w = &cfg.score;
    let white = 1.0 - (a.duv / w.worst_duv).min(1.0);
    let tone = 1.0 - ((a.gamma_avg - target_gamma).abs() / w.worst_gamma_error).min(1.0);
    let contrast = a.contrast.map_or(1.0, |c| (c / 1000.0).min(1.0));
    let range = a.srgb_area_pct.map_or(0.5, |p| (p / 100.0).min(1.0));
    let mut parts = vec![
        (w.white, white),
        (w.tone, tone),
        (w.contrast, contrast),
        (w.range, range),
    ];
    if let Some(e) = evenness {
        parts.push((w.evenness, e));
    }
    let total_w: f64 = parts.iter().map(|p| p.0).sum();
    let measured = parts.iter().map(|(wt, v)| wt * v).sum::<f64>() / total_w.max(f64::EPSILON);
    // A cited fact with a score weighs `known_weight`; a model with no cited number scores on the checks alone.
    let total = known.and_then(|k| k.accuracy_score).map_or(measured, |s| {
        (1.0 - w.known_weight) * measured + w.known_weight * s
    });
    let mut why = vec![(
        if a.duv < 0.004 {
            "why_white_close"
        } else if a.uv_is_blue() {
            "why_white_blue"
        } else {
            "why_white_warm"
        },
        vec![("duv", format!("{:.4}", a.duv))],
    )];
    if let Some(e) = evenness {
        why.push((
            if e >= 0.7 {
                "why_even_good"
            } else {
                "why_even_poor"
            },
            vec![("pct", format!("{:.0}", e * 100.0))],
        ));
    }
    if let Some(k) = known
        && k.factory_calibrated
    {
        why.push(("why_factory", vec![("model", k.model.clone())]));
    }
    (total, why)
}

impl Analysis {
    /// True when the white sits on the blue side of D65.
    pub fn uv_is_blue(&self) -> bool {
        self.white_uv[1] < crate::solve::D65_UV[1]
    }
}
