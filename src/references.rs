//! Saved references: a measured screen that other screens can be matched to, kept as numbers so the stick works on any
//! computer. The kit's own come from `data/references.toml`; the person's own are written to
//! `Displays/References/<Name>.json` after a measurement and win over a kit reference with the same name.
//!
//! A reference is only comparable with readings made with the same observer (`observer.rs`). A different correction
//! file is allowed, and the program says what that costs.

use crate::{
    analyse::Analysis, argyll::Curve, data::read_toml, naming::Naming, observer::Observers, paths,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reference {
    /// The name people see. Also the file name on the stick.
    pub name: String,
    /// The library model it was measured on (`<brand>/<model>`), for the colorimeter self-check.
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub panel_tech: String,
    pub white_xy: [f64; 2],
    pub nits: f64,
    /// `power`, `bt1886` or `srgb`.
    pub curve: String,
    #[serde(default)]
    pub gamma: Option<f64>,
    /// Observer id (`observer.rs`) the numbers were worked out with.
    pub observer: String,
    /// The correction file the reading used (its file name); empty when none.
    #[serde(default)]
    pub correction: String,
    /// Date, `YYYY-MM-DD`.
    pub measured: String,
    /// The computer it was measured on.
    #[serde(default)]
    pub computer: String,
    /// Colour range, percent of the sRGB triangle.
    #[serde(default)]
    pub range_pct: Option<f64>,
    #[serde(default)]
    pub note: String,
    /// True when it was saved on the stick by a person, not shipped with the kit.
    #[serde(skip)]
    pub saved: bool,
}

#[derive(Debug, Deserialize)]
struct File {
    #[serde(default)]
    reference: Vec<Reference>,
}

/// A reason a reference cannot be matched exactly with the readings being made now. The text keys are
/// `ref_limit_<id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Limit {
    /// A different observer: not comparable at all.
    Observer,
    /// A different correction file: comparable, but the two corrections' own differences add to the match.
    Correction,
}

impl Limit {
    pub fn key(&self) -> &'static str {
        match self {
            Limit::Observer => "ref_limit_observer",
            Limit::Correction => "ref_limit_correction",
        }
    }

    /// True when the reference cannot be used.
    pub fn blocks(&self) -> bool {
        matches!(self, Limit::Observer)
    }
}

impl Reference {
    pub fn curve_kind(&self) -> Curve {
        let g = self.gamma.unwrap_or(2.2);
        match self.curve.as_str() {
            "bt1886" => Curve::Bt1886(g),
            "srgb" => Curve::Srgb,
            _ => Curve::Power(g),
        }
    }

    /// The correction file's name without its hash prefix or extension, for people ("msi mag 272q x50 wg").
    pub fn correction_label(&self) -> String {
        correction_label(&self.correction)
    }

    /// What stops, or costs accuracy, when this reference is used with readings made with `observer` and the
    /// correction file `correction` (its file name; empty for none).
    pub fn limits(&self, obs: &Observers, observer: &str, correction: &str) -> Vec<Limit> {
        let mut v = vec![];
        if !obs.comparable(&self.observer, observer) {
            v.push(Limit::Observer);
        } else if self.correction != correction {
            v.push(Limit::Correction);
        }
        v
    }

    pub fn usable(&self, obs: &Observers, observer: &str) -> bool {
        obs.comparable(&self.observer, observer)
    }

    /// A reference from a finished measurement of a screen.
    #[allow(clippy::too_many_arguments)]
    pub fn from_measurement(
        name: &str,
        library: Option<String>,
        panel_tech: &str,
        a: &Analysis,
        curve: &Curve,
        observer: &str,
        correction: &str,
        computer: &str,
    ) -> Reference {
        let (kind, gamma) = match curve {
            Curve::Power(g) => ("power", Some(*g)),
            Curve::Bt1886(g) => ("bt1886", Some(*g)),
            Curve::Srgb => ("srgb", None),
        };
        Reference {
            name: name.to_string(),
            library,
            panel_tech: panel_tech.to_string(),
            white_xy: a.white_xy,
            nits: a.white_nits,
            curve: kind.to_string(),
            gamma,
            observer: observer.to_string(),
            correction: correction.to_string(),
            measured: chrono::Local::now().format("%Y-%m-%d").to_string(),
            computer: computer.to_string(),
            range_pct: a.srgb_area_pct,
            note: String::new(),
            saved: true,
        }
    }
}

/// A correction file's name without its hash prefix, extension and underscores.
pub fn correction_label(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let stem = match stem.split_once('_') {
        Some((h, rest)) if h.len() == 32 && h.chars().all(|c| c.is_ascii_hexdigit()) => rest,
        _ => stem,
    };
    stem.replace(['_', '-'], " ")
}

/// `Displays/References/`.
pub fn dir() -> PathBuf {
    paths::displays_dir().join("References")
}

/// The kit's own references.
pub fn kit() -> Result<Vec<Reference>> {
    Ok(read_toml::<File>(&paths::data_dir().join("references.toml"))?.reference)
}

/// The kit's references and the ones saved on the stick; a saved one replaces a kit one of the same name.
pub fn load_all() -> Vec<Reference> {
    let mut all = kit().unwrap_or_default();
    if let Ok(rd) = fs::read_dir(dir()) {
        let mut saved: Vec<Reference> = rd
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| fs::read_to_string(e.path()).ok())
            .filter_map(|t| serde_json::from_str::<Reference>(&t).ok())
            .collect();
        saved.sort_by(|a, b| a.name.cmp(&b.name));
        for mut r in saved {
            r.saved = true;
            all.retain(|k| k.name != r.name);
            all.push(r);
        }
    }
    all
}

/// Write a reference to the stick. Nothing is overwritten silently: a second save of the same name replaces the first
/// one's file, so the old one is kept beside it as `<Name> (earlier).json` once.
pub fn save(r: &Reference) -> Result<PathBuf> {
    let d = dir();
    fs::create_dir_all(&d).with_context(|| format!("cannot create {}", d.display()))?;
    let file = d.join(format!("{}.json", Naming::load().safe(&r.name)));
    if file.is_file() {
        let old = d.join(format!("{} (earlier).json", Naming::load().safe(&r.name)));
        if !old.exists() {
            fs::copy(&file, &old)?;
        }
    }
    fs::write(&file, serde_json::to_string_pretty(r)?)
        .with_context(|| format!("cannot write {}", file.display()))?;
    Ok(file)
}

/// The kit's reference for a library model, for the self-check.
pub fn for_library<'a>(all: &'a [Reference], slug: &str) -> Option<&'a Reference> {
    all.iter().find(|r| r.library.as_deref() == Some(slug))
}
