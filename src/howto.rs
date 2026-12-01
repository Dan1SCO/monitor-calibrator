//! How to fix a finding on the person's own device: the steps from `data/howto.toml`, most specific first.

use crate::{data::read_toml, paths};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    pub task: String,
    #[serde(rename = "for")]
    pub target: String,
    pub steps: Vec<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub verified: bool,
}

/// An optional step that improves the result, shown under one "Recommended" label with its benefit.
#[derive(Debug, Clone, Deserialize)]
pub struct Recommended {
    pub task: String,
    /// The condition the code checks before showing it; never shown when the benefit does not hold for this screen.
    pub applies: String,
    pub benefit: String,
    #[serde(default)]
    pub notes: Vec<String>,
    pub end_offer: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HowTo {
    #[serde(default)]
    pub may_differ: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub skip: String,
    #[serde(default)]
    entry: Vec<Entry>,
    #[serde(default)]
    pub recommended: Vec<Recommended>,
}

/// The device a finding is about, as the keys it can match.
#[derive(Debug, Clone, Default)]
pub struct Device {
    pub model: Option<String>,
    pub families: Vec<String>,
    pub brand: Option<String>,
}

/// The steps to show: the entry, and the "may differ" line when it is unverified and not for this exact model.
pub struct Steps<'a> {
    pub entry: &'a Entry,
    pub note: Option<String>,
}

impl HowTo {
    pub fn load() -> HowTo {
        read_toml(&paths::data_dir().join("howto.toml")).unwrap_or_default()
    }

    /// The most specific entry for a task on a device: model, family, brand, then generic. None means the task and
    /// model go to the "models to look up" list.
    pub fn steps(&self, task: &str, d: &Device) -> Option<Steps<'_>> {
        let keys = d
            .model
            .iter()
            .map(|m| format!("model:{m}"))
            .chain(d.families.iter().map(|f| format!("family:{f}")))
            .chain(
                d.brand
                    .iter()
                    .map(|b| format!("brand:{}", b.to_lowercase())),
            )
            .chain(std::iter::once("generic".to_string()));
        for k in keys {
            if let Some(e) = self.entry.iter().find(|e| e.task == task && e.target == k) {
                let exact = k.starts_with("model:");
                let note = (!e.verified && !exact && k != "generic").then(|| {
                    self.may_differ
                        .replace("{brand}", d.brand.as_deref().unwrap_or("this maker"))
                });
                return Some(Steps { entry: e, note });
            }
        }
        None
    }

    /// The Recommended step for a condition the kit found, if one is listed.
    pub fn recommended_for(&self, condition: &str) -> Option<&Recommended> {
        self.recommended.iter().find(|r| r.applies == condition)
    }

    /// The steps for a fix on the computer itself, by operating system.
    pub fn computer_steps(&self, task: &str) -> Option<&Entry> {
        let os = if cfg!(target_os = "macos") {
            "os:macos"
        } else {
            "os:windows"
        };
        self.entry.iter().find(|e| e.task == task && e.target == os)
    }
}
