//! The observer a reading is worked out with (`data/observers.toml`), and the rule that readings made with different
//! observers are never compared. Argyll takes the observer as `-Q` and only applies it when the colorimeter works from a
//! spectral correction (a CCSS file).

use crate::{data::read_toml, paths};
use anyhow::{Result, bail};
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
pub struct Observer {
    pub id: String,
    pub label: String,
    pub note: String,
    /// The name Argyll's `-Q` takes. None: this observer cannot be measured here.
    #[serde(default)]
    pub argyll: Option<String>,
    #[serde(default)]
    pub experimental: bool,
    #[serde(default)]
    pub needs_ccss: bool,
    /// Whether brightness readings made with it are true cd/m2.
    #[serde(default = "yes")]
    pub photometric: bool,
    #[serde(default = "yes")]
    pub measurable: bool,
    /// Observers in one group give numbers that can be compared.
    pub group: String,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
struct Rules {
    never_mix_ccmx_across_observers: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Observers {
    pub default: String,
    pub observer: Vec<Observer>,
    rules: Rules,
}

/// How a colorimeter correction file is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectionKind {
    /// No correction: the colorimeter's own numbers.
    None,
    /// A spectral sample of the screen (`.ccss`): works with any colorimeter and any observer Argyll offers.
    Ccss,
    /// A matrix (`.ccmx`): tied to one colorimeter and one observer.
    Ccmx,
}

impl CorrectionKind {
    pub fn of(path: Option<&Path>) -> CorrectionKind {
        match path
            .and_then(|p| p.extension())
            .map(|e| e.to_string_lossy().to_lowercase())
            .as_deref()
        {
            Some("ccss") => CorrectionKind::Ccss,
            Some("ccmx") => CorrectionKind::Ccmx,
            _ => CorrectionKind::None,
        }
    }
}

pub fn load() -> Result<Observers> {
    read_toml(&paths::data_dir().join("observers.toml"))
}

impl Observers {
    pub fn get(&self, id: &str) -> Option<&Observer> {
        self.observer.iter().find(|o| o.id == id)
    }

    pub fn default_observer(&self) -> Option<&Observer> {
        self.get(&self.default)
    }

    /// Observers that can be offered for measuring.
    pub fn choices(&self) -> impl Iterator<Item = &Observer> {
        self.observer.iter().filter(|o| o.measurable)
    }

    /// The `-Q` value for a measuring run, or None to leave it at the colorimeter's own (the default observer).
    /// Fails, in plain terms the caller turns into a text key, when the observer cannot be used with this correction.
    pub fn argyll_flag(&self, id: &str, correction: CorrectionKind) -> Result<Option<String>> {
        let Some(o) = self.get(id) else {
            bail!("observer_unknown");
        };
        if !o.measurable {
            bail!("observer_not_measurable");
        }
        if id == self.default {
            return Ok(None);
        }
        if o.needs_ccss && correction != CorrectionKind::Ccss {
            bail!("observer_needs_ccss");
        }
        if correction == CorrectionKind::Ccmx && self.rules.never_mix_ccmx_across_observers {
            bail!("observer_ccmx");
        }
        Ok(o.argyll.clone())
    }

    /// True when two readings can be compared: same observer group.
    pub fn comparable(&self, a: &str, b: &str) -> bool {
        match (self.get(a), self.get(b)) {
            (Some(x), Some(y)) => x.group == y.group,
            _ => false,
        }
    }

    /// Whether brightness numbers from this observer are real cd/m2.
    pub fn photometric(&self, id: &str) -> bool {
        self.get(id).is_none_or(|o| o.photometric)
    }
}

/// The observers file, or the built-in default when it cannot be read, so a damaged stick still measures in the
/// standard way.
pub fn load_or_default() -> Observers {
    load().unwrap_or_else(|_| Observers {
        default: "1931_2".into(),
        observer: vec![Observer {
            id: "1931_2".into(),
            label: "Standard (CIE 1931, 2 degrees)".into(),
            note: String::new(),
            argyll: Some("1931_2".into()),
            experimental: false,
            needs_ccss: false,
            photometric: true,
            measurable: true,
            group: "cie1931".into(),
        }],
        rules: Rules {
            never_mix_ccmx_across_observers: true,
        },
    })
}
