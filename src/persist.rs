//! How a monitor keeps what the kit set, chosen from data. Layers, later wins: `[generic]` and the brand in
//! `data/persist.toml`, a `[persist]` ([`Spec`]) in a panel, model or monitor file, then what the power test learned
//! ([`Store`]). The save itself is `changes::Applier::finish`.

use crate::{
    changes::{Keeper, Value},
    data::read_toml,
    display::Display,
    paths,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

/// The save strategies (the keys of `[strategy.*]` in `data/persist.toml`).
pub const DDC_SAVE: &str = "ddc_save";
pub const OSD_CONFIRM: &str = "osd_confirm";
pub const OS_SIDE: &str = "os_side";
pub const VENDOR_APP: &str = "vendor_app";

/// What a library model, panel, brand entry or the kit's own monitor file says about keeping settings. Every field
/// is optional: a later layer only overrides what it states.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Spec {
    /// The strategies, in the order they matter (`ddc_save`, `auto`, `osd_confirm`, `vendor_app`, `os_side`).
    #[serde(default)]
    pub strategy: Vec<String>,
    /// Used instead of `ddc_save` when the monitor does not list the save command.
    #[serde(default)]
    pub fallback: Option<String>,
    /// False turns the save command off for a monitor that mishandles it. Default: true when it is listed.
    #[serde(default)]
    pub save_after_write: Option<bool>,
    /// Menu-only settings the monitor keeps by itself (the kit has no way to write them).
    #[serde(default)]
    pub kept_by_monitor: Vec<String>,
    /// A brand's own program that may hold or override the settings.
    #[serde(default)]
    pub vendor_app: Option<String>,
    /// A guided step specific to this monitor, in plain words (for `osd_confirm`).
    #[serde(default)]
    pub osd_note: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// Where this came from; a guess says so.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub guess: Option<bool>,
}

impl Spec {
    /// This layer over `base`: whatever this one states wins.
    pub fn over(&self, base: &Spec) -> Spec {
        let pick =
            |a: &Vec<String>, b: &Vec<String>| if a.is_empty() { b.clone() } else { a.clone() };
        Spec {
            strategy: pick(&self.strategy, &base.strategy),
            fallback: self.fallback.clone().or_else(|| base.fallback.clone()),
            save_after_write: self.save_after_write.or(base.save_after_write),
            kept_by_monitor: pick(&self.kept_by_monitor, &base.kept_by_monitor),
            vendor_app: self.vendor_app.clone().or_else(|| base.vendor_app.clone()),
            osd_note: self.osd_note.clone().or_else(|| base.osd_note.clone()),
            note: self.note.clone().or_else(|| base.note.clone()),
            source: self.source.clone().or_else(|| base.source.clone()),
            guess: self.guess.or(base.guess),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.strategy.is_empty()
            && self.fallback.is_none()
            && self.save_after_write.is_none()
            && self.kept_by_monitor.is_empty()
            && self.vendor_app.is_none()
            && self.osd_note.is_none()
            && self.note.is_none()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveCfg {
    pub settle_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PowerCfg {
    pub ddc_codes: Vec<u8>,
    pub how: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignInCfg {
    pub default_on: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StrategyDef {
    pub keeps: String,
    pub label: String,
    /// The sentence a Mac shows instead, when it differs.
    #[serde(default)]
    pub label_mac: Option<String>,
}

impl StrategyDef {
    /// The text key to show on this system.
    pub fn text_key(&self) -> &str {
        match (&self.label_mac, cfg!(target_os = "macos")) {
            (Some(m), true) => m,
            _ => &self.label,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Brand {
    pub id: String,
    #[serde(default)]
    pub pnp: Vec<String>,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(flatten)]
    pub spec: Spec,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub save: SaveCfg,
    pub power_test: PowerCfg,
    pub sign_in: SignInCfg,
    pub strategy: BTreeMap<String, StrategyDef>,
    pub generic: Spec,
    #[serde(default)]
    pub brand: Vec<Brand>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("persist.toml"))
}

/// The wait after the save command; the standard's own figure when the data file cannot be read.
pub fn settle_ms() -> u64 {
    config().map_or(400, |c| c.save.settle_ms)
}

impl Config {
    fn brand_of(&self, d: &Display, brand_name: &str) -> Option<&Brand> {
        let vendor = d.edid.as_ref().map(|e| e.vendor.to_uppercase());
        let brand = brand_name.to_lowercase();
        // Whole words only: "Elgato" is not an "LG".
        let name: Vec<String> = d
            .name
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_string)
            .collect();
        self.brand
            .iter()
            .find(|b| !brand.is_empty() && b.names.contains(&brand))
            .or_else(|| {
                self.brand
                    .iter()
                    .find(|b| vendor.as_ref().is_some_and(|v| b.pnp.contains(v)))
            })
            .or_else(|| {
                self.brand
                    .iter()
                    .find(|b| b.names.iter().any(|n| name.contains(n)))
            })
    }
}

/// What applies to one screen, once every layer is read.
#[derive(Debug, Clone, Default)]
pub struct Resolved {
    /// The brand entry that matched, empty for none.
    pub brand: String,
    /// In order; always ends with `os_side`.
    pub strategies: Vec<String>,
    /// Send "Save Current Settings" after the kit's DDC changes (when the monitor lists it).
    pub ddc_save: bool,
    pub kept_by_monitor: Vec<String>,
    pub vendor_app: Option<String>,
    pub osd_note: Option<String>,
    pub note: Option<String>,
    /// Where each part came from, for the details line.
    pub sources: Vec<String>,
    pub guess: bool,
    /// Learned on a real unit: it lost its settings even after the save was sent.
    pub forgets: bool,
    /// When it was last tested, from the learned record.
    pub tested: Option<String>,
}

impl Resolved {
    pub fn has(&self, strategy: &str) -> bool {
        self.strategies.iter().any(|s| s == strategy)
    }
}

/// Work out the strategy for one screen. `spec` is the library/monitor-file layer (already merged); `lists_save` is
/// whether the monitor's capability string lists command 0x0C (None when it was not read yet); `learned` is what the
/// power test found on this very unit.
pub fn resolve(
    cfg: &Config,
    d: &Display,
    brand_name: &str,
    spec: Option<&Spec>,
    lists_save: Option<bool>,
    learned: Option<&Learned>,
) -> Resolved {
    let brand = cfg.brand_of(d, brand_name);
    let base = brand.map_or_else(|| cfg.generic.clone(), |b| b.spec.over(&cfg.generic));
    let merged = spec.map_or_else(|| base.clone(), |s| s.over(&base));
    let mut out = Resolved {
        brand: brand.map(|b| b.id.clone()).unwrap_or_default(),
        kept_by_monitor: merged.kept_by_monitor.clone(),
        vendor_app: merged.vendor_app.clone(),
        osd_note: merged.osd_note.clone(),
        note: merged.note.clone(),
        guess: merged.guess.unwrap_or(false),
        ..Resolved::default()
    };
    out.sources = [
        brand.and_then(|b| b.spec.source.clone()),
        spec.and_then(|s| s.source.clone()),
    ]
    .into_iter()
    .flatten()
    .collect();
    if d.built_in {
        // A built-in screen has no DDC: the computer holds everything.
        out.strategies = vec![OS_SIDE.to_string()];
        return out;
    }
    let fallback = merged
        .fallback
        .clone()
        .unwrap_or_else(|| OSD_CONFIRM.to_string());
    let mut strategies: Vec<String> = Vec::new();
    for s in &merged.strategy {
        // A monitor that does not list the save command cannot be told to keep anything.
        let s = if s == DDC_SAVE && lists_save == Some(false) {
            &fallback
        } else {
            s
        };
        if !strategies.contains(s) {
            strategies.push(s.clone());
        }
    }
    out.ddc_save = strategies.iter().any(|s| s == DDC_SAVE)
        && merged.save_after_write != Some(false)
        && lists_save != Some(false);
    if let Some(l) = learned {
        out.tested = l.tested.clone();
        if l.forgets {
            // The save did not help on this unit: the person's own step is the way, and the screen says so.
            out.forgets = true;
            if !strategies.iter().any(|s| s == OSD_CONFIRM) {
                strategies.push(OSD_CONFIRM.to_string());
            }
        }
    }
    if !strategies.iter().any(|s| s == OS_SIDE) {
        strategies.push(OS_SIDE.to_string());
    }
    out.strategies = strategies;
    out
}

/// One setting as it was read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reading {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub kept_by: Keeper,
    pub value: Value,
}

/// A power test that has started: what was read before the monitor was switched off. Kept on disk first, so a
/// restart of the computer does not lose it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pending {
    pub started: String,
    /// Whether the monitor had been told to keep its settings before this reading (the last save came after the
    /// last change in the log).
    pub saved_before: bool,
    pub readings: Vec<Reading>,
    #[serde(default)]
    pub sweep: BTreeMap<u8, (u32, u32)>,
}

/// Every monitor code that answers, codes 0x00 to 0xFF (reads only, the manufacturer codes included). Slow on a monitor
/// that answers few codes, so it is taken in the power test only.
pub fn sweep(d: &Display) -> BTreeMap<u8, (u32, u32)> {
    let Ok(mut ddc) = crate::ddc::Ddc::open(d) else {
        return BTreeMap::new();
    };
    (0..=u8::MAX)
        .filter_map(|c| ddc.read(c).ok().map(|v| (c, (v.cur, v.max))))
        .collect()
}

/// The verdict on one setting after the power test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Kept,
    Lost,
    /// Could not be read the second time.
    Unknown,
}

/// What the last power test of one screen found.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Learned {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tested: Option<String>,
    /// "monitor_off" or "restart".
    #[serde(default)]
    pub how: Option<String>,
    /// The monitor lost settings it should have kept, although the save command had been sent.
    #[serde(default)]
    pub forgets: bool,
    /// The strategy that held (`ddc_save` when everything the monitor holds survived after a save).
    #[serde(default)]
    pub worked: Option<String>,
    #[serde(default)]
    pub results: BTreeMap<String, Verdict>,
    #[serde(default)]
    pub pending: Option<Pending>,
    /// The menu-only settings as last measured (`fingerprint.rs`).
    #[serde(default)]
    pub fingerprint: Option<crate::fingerprint::Fingerprint>,
    /// Every monitor code that answered at the last power test, as (current, largest): the baseline of the start-up hint.
    #[serde(default)]
    pub sweep: BTreeMap<u8, (u32, u32)>,
}

/// `Displays/persist.json`: per screen key (see `Naming::screen_key`), plus the person's sign-in choice. Missing
/// fields in an older file read as empty, so nothing already learned is ever dropped.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    /// "Put my settings back when I sign in": off until the person turns it on.
    #[serde(default)]
    pub sign_in_restore: bool,
    #[serde(default)]
    pub screens: BTreeMap<String, Learned>,
}

pub fn store_path() -> PathBuf {
    paths::displays_dir().join("persist.json")
}

impl Store {
    pub fn load() -> Store {
        fs::read_to_string(store_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, key: &str) -> Option<&Learned> {
        self.screens.get(key)
    }

    /// Written to a temporary file and moved over the old one, so a crash never leaves half a file.
    pub fn save(&self) -> Result<()> {
        let path = store_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(&tmp, &path).with_context(|| format!("cannot save {}", path.display()))
    }
}
