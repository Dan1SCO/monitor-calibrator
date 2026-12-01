//! Matching screens to each other: what a screen can match of a reference (white, tone, brightness, colour range)
//! and which screen is the most accurate. Both read measured values only; the words come from `data/ui/en.toml`.

use crate::{analyse::Analysis, data::KnownModel};

/// One line of "What can be matched".
#[derive(Debug, Clone)]
pub struct Match {
    /// `white`, `tone`, `brightness` or `range`; the texts are `match_<what>_<ok|no>`.
    pub what: &'static str,
    pub ok: bool,
    /// Numbers for the text: (name, value).
    pub vars: Vec<(&'static str, String)>,
}

/// What `disp` can match of `reference`. `max_nits` is the most light the screen is known to give (its reading at
/// full brightness when that can be told, else the reading it has now).
pub fn feasible(reference: &Analysis, disp: &Analysis, max_nits: f64) -> Vec<Match> {
    let mut rows = vec![
        Match {
            what: "white",
            ok: true,
            vars: vec![],
        },
        Match {
            what: "tone",
            ok: true,
            vars: vec![],
        },
    ];
    rows.push(Match {
        what: "brightness",
        ok: max_nits >= reference.white_nits * 0.95,
        vars: vec![
            ("reach", format!("{max_nits:.0}")),
            ("goal", format!("{:.0}", reference.white_nits)),
        ],
    });
    if let (Some(r), Some(d)) = (reference.srgb_area_pct, disp.srgb_area_pct) {
        rows.push(Match {
            what: "range",
            ok: d >= r * 0.95,
            vars: vec![],
        });
    }
    rows
}

/// The reasons behind a score: a text key and the numbers for it.
pub type Why = Vec<(&'static str, Vec<(&'static str, String)>)>;

/// A score from 0 to 1 and the reasons behind it.
pub fn score(a: &Analysis, known: Option<&KnownModel>) -> (f64, Why) {
    let white = 1.0 - (a.duv / 0.02).min(1.0);
    let tone = 1.0 - ((a.gamma_avg - 2.2).abs() / 0.5).min(1.0);
    let contrast = a.contrast.map_or(1.0, |c| (c / 1000.0).min(1.0));
    let range = a.srgb_area_pct.map_or(0.5, |p| (p / 100.0).min(1.0));
    let measured = 0.4 * white + 0.25 * tone + 0.15 * contrast + 0.2 * range;
    let total = known.map_or(measured, |k| 0.7 * measured + 0.3 * k.accuracy_score);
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
