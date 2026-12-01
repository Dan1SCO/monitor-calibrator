//! The data files the generic code reads: tools, targets, monitors, panel types, known models, UI text.
//! New monitors and presets are added by adding data, with no rebuild.

use crate::{display::Display, paths};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

fn read_toml<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let text =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("cannot parse {}", path.display()))
}

// ---- tools.toml -----------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ToolsFile {
    pub argyll: ArgyllPins,
}

#[derive(Debug, Deserialize)]
pub struct ArgyllPins {
    pub version: String,
    pub licence_url: String,
    pub source_url: String,
    pub package: Vec<Package>,
}

#[derive(Debug, Deserialize)]
pub struct Package {
    /// Folder under `tools/`.
    pub platform: String,
    pub url: String,
    pub sha256: String,
}

pub fn tools() -> Result<ToolsFile> {
    read_toml(&paths::data_dir().join("tools.toml"))
}

// ---- targets.toml ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct Target {
    pub title: String,
    pub white_xy: [f64; 2],
    /// "power", "bt1886" or "srgb".
    pub curve: String,
    /// Gamma for "power" and "bt1886".
    pub gamma: Option<f64>,
    /// Brightness goal in cd/m2. None: the display's own maximum, or the reference's when matching.
    pub nits: Option<f64>,
    pub note: String,
}

#[derive(Debug, Deserialize)]
struct TargetsFile {
    target: BTreeMap<String, Target>,
}

pub fn targets() -> Result<BTreeMap<String, Target>> {
    Ok(read_toml::<TargetsFile>(&paths::data_dir().join("targets.toml"))?.target)
}

// ---- monitors/*.toml and ccss/panel-types.toml ----------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
pub struct Traps {
    #[serde(default)]
    pub oled_dims_static: bool,
    #[serde(default)]
    pub local_dimming: bool,
    #[serde(default)]
    pub needs_gamut_clamp: bool,
}

#[derive(Debug, Deserialize)]
pub struct MonitorFile {
    pub name: String,
    /// EDID manufacturer letters and product code.
    pub vendor: String,
    pub product: u16,
    pub panel_tech: String,
    #[serde(default)]
    pub colour_space_modes: Vec<String>,
    /// A correction file in `data/ccss/` that overrides the panel-type one.
    pub ccss: Option<String>,
    /// Standard codes this monitor may be written with (narrows the program's own list).
    pub ddc_allowed: Option<Vec<u8>>,
    /// Text keys of menu steps done by hand, in order.
    #[serde(default)]
    pub osd_steps_by_hand: Vec<String>,
    #[serde(default)]
    pub traps: Traps,
}

pub fn monitors() -> Result<Vec<MonitorFile>> {
    let dir = paths::data_dir().join("monitors");
    let mut out = Vec::new();
    for e in fs::read_dir(&dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "toml") {
            out.push(read_toml(&p)?);
        }
    }
    Ok(out)
}

/// The data file for this display, matched by EDID vendor and product.
pub fn monitor_for<'a>(files: &'a [MonitorFile], d: &Display) -> Option<&'a MonitorFile> {
    let e = d.edid.as_ref()?;
    files
        .iter()
        .find(|m| m.vendor == e.vendor && m.product == e.product)
}

#[derive(Debug, Deserialize)]
pub struct PanelType {
    pub ccss: String,
    pub note: String,
}

#[derive(Debug, Deserialize)]
struct PanelTypesFile {
    panel: BTreeMap<String, PanelType>,
}

pub fn panel_types() -> Result<BTreeMap<String, PanelType>> {
    Ok(
        read_toml::<PanelTypesFile>(&paths::data_dir().join("ccss").join("panel-types.toml"))?
            .panel,
    )
}

/// Pick the colorimeter correction: the monitor's own file, then its panel type. None means no correction.
pub fn ccss_for(m: Option<&MonitorFile>, panels: &BTreeMap<String, PanelType>) -> Option<PathBuf> {
    let m = m?;
    let name = m
        .ccss
        .clone()
        .or_else(|| panels.get(&m.panel_tech).map(|p| p.ccss.clone()))?;
    Some(paths::data_dir().join("ccss").join(name))
}

// ---- known-models.toml ----------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct KnownModel {
    pub model: String,
    pub accuracy_score: f64,
    pub factory_calibrated: bool,
    /// Where the fact comes from. A model without one is never loaded.
    pub source: String,
}

#[derive(Debug, Deserialize)]
struct KnownFile {
    #[serde(default)]
    model: Vec<KnownModel>,
}

pub fn known_models() -> Result<Vec<KnownModel>> {
    let f: KnownFile = read_toml(&paths::data_dir().join("known-models.toml"))?;
    Ok(f.model
        .into_iter()
        .filter(|m| !m.source.trim().is_empty())
        .collect())
}

// ---- ui/en.toml -----------------------------------------------------------------------------------------------

/// All screen words, looked up by key.
pub struct Texts(BTreeMap<String, String>);

impl Texts {
    pub fn load() -> Result<Texts> {
        Ok(Texts(read_toml(
            &paths::data_dir().join("ui").join("en.toml"),
        )?))
    }

    /// The text for a key; a missing key shows itself so the gap is visible.
    pub fn get(&self, key: &str) -> String {
        self.0
            .get(key)
            .cloned()
            .unwrap_or_else(|| format!("[{key}]"))
    }
}
