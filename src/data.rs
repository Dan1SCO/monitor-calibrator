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
    /// The value of the red, green and blue gains (0x16, 0x18, 0x1A) that counts as normal. The white loop never sets
    /// a gain above this or above the value it started with, whichever is higher.
    pub gain_nominal: Option<u32>,
    /// The colour preset (0x14) the monitor must be in for the gains to do anything (its "User" mode).
    pub gains_need_preset: Option<u32>,
    #[serde(default)]
    pub traps: Traps,
}

/// Every monitor data file that can be read, and one plain line for each that cannot (named, so the typo is found).
/// One bad file never hides the others.
pub fn monitors() -> Result<(Vec<MonitorFile>, Vec<String>)> {
    let dir = paths::data_dir().join("monitors");
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for e in fs::read_dir(&dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "toml") {
            match read_toml(&p) {
                Ok(m) => out.push(m),
                Err(e) => bad.push(format!("{e:#}")),
            }
        }
    }
    Ok((out, bad))
}

/// What to do for a screen with no data file of its own (`data/generic-monitor.toml`).
#[derive(Debug, Deserialize)]
pub struct GenericMonitor {
    #[serde(default)]
    pub osd_steps_by_hand: Vec<String>,
}

/// The generic fallback; the built-in default when the file is missing, so a damaged stick still works.
pub fn generic_monitor() -> &'static GenericMonitor {
    static GENERIC: std::sync::OnceLock<GenericMonitor> = std::sync::OnceLock::new();
    GENERIC.get_or_init(|| {
        read_toml(&paths::data_dir().join("generic-monitor.toml")).unwrap_or(GenericMonitor {
            osd_steps_by_hand: [
                "osd_general_1",
                "osd_general_2",
                "osd_general_3",
                "osd_general_4",
            ]
            .map(String::from)
            .to_vec(),
        })
    })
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
    /// Where the correction file comes from, when it was not measured here.
    #[serde(default)]
    pub source: Option<String>,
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

/// Pick the colorimeter correction: the monitor's own file, then its panel type, each only when the file is on the
/// stick. None means no correction. [`ccss_missing`] names a file that was asked for and is not there.
pub fn ccss_for(m: Option<&MonitorFile>, panels: &BTreeMap<String, PanelType>) -> Option<PathBuf> {
    let m = m?;
    let dir = paths::data_dir().join("ccss");
    m.ccss
        .iter()
        .chain(panels.get(&m.panel_tech).map(|p| &p.ccss))
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// The correction file a monitor's data file names that is not on the stick, if any.
pub fn ccss_missing(m: &MonitorFile) -> Option<String> {
    m.ccss
        .as_ref()
        .filter(|n| !paths::data_dir().join("ccss").join(n).is_file())
        .cloned()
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

impl Texts {
    pub fn empty() -> Texts {
        Texts(BTreeMap::new())
    }

    /// The text for a key with `{name}` markers replaced.
    pub fn fmt(&self, key: &str, vars: &[(&str, String)]) -> String {
        let mut s = self.get(key);
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }
}

// ---- flow.toml ------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct StepDef {
    pub id: String,
    /// Goals that include this step; empty means all.
    #[serde(default)]
    pub goals: Vec<String>,
    #[serde(default)]
    pub per_display: bool,
    /// Per-display steps that run for every connected screen, not only the ones chosen to calibrate.
    #[serde(default)]
    pub all_screens: bool,
    /// A named condition (see `flow::Flow`).
    pub when: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FlowFile {
    step: Vec<StepDef>,
}

pub fn flow_steps() -> Result<Vec<StepDef>> {
    Ok(read_toml::<FlowFile>(&paths::data_dir().join("flow.toml"))?.step)
}

// ---- pipeline.toml --------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct StageRule {
    pub contains: String,
    pub key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VerdictBand {
    pub name: String,
    pub max_duv: f64,
    pub max_gamma_error: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pipeline {
    pub quality: char,
    pub refine_rounds: u32,
    pub expected_measurements: u32,
    pub minutes_per_calibration: u32,
    pub brightness_band_pct: f64,
    pub brightness_rounds: u32,
    pub white_rounds: u32,
    pub white_goal_duv: f64,
    pub white_gain_exponent: f64,
    pub default_nits: f64,
    pub warmup_default_minutes: u32,
    pub read_pause_ms: u64,
    #[serde(default)]
    pub warmup_minutes: BTreeMap<String, u32>,
    #[serde(default)]
    pub stage: Vec<StageRule>,
    #[serde(default)]
    pub verdict: Vec<VerdictBand>,
}

impl Pipeline {
    pub fn load() -> Result<Pipeline> {
        read_toml(&paths::data_dir().join("pipeline.toml"))
    }

    pub fn warmup_for(&self, panel_tech: Option<&str>) -> u32 {
        panel_tech
            .and_then(|t| self.warmup_minutes.get(t).copied())
            .unwrap_or(self.warmup_default_minutes)
    }

    /// The verdict word key for a finished measurement.
    pub fn verdict(&self, duv: f64, gamma_error: f64) -> &str {
        self.verdict
            .iter()
            .find(|b| duv <= b.max_duv && gamma_error <= b.max_gamma_error)
            .or(self.verdict.last())
            .map_or("still_off", |b| b.name.as_str())
    }
}

// ---- reference-kinds.toml -------------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct ReferenceKind {
    pub id: String,
    pub tech: String,
    pub label_key: String,
}

#[derive(Debug, Deserialize)]
struct KindsFile {
    kind: Vec<ReferenceKind>,
}

pub fn reference_kinds() -> Result<Vec<ReferenceKind>> {
    Ok(read_toml::<KindsFile>(&paths::data_dir().join("reference-kinds.toml"))?.kind)
}

/// The colorimeter correction for a panel technology, when `data/ccss/panel-types.toml` has one and its file exists.
pub fn ccss_for_tech(tech: &str, panels: &BTreeMap<String, PanelType>) -> Option<PathBuf> {
    let p = paths::data_dir().join("ccss").join(&panels.get(tech)?.ccss);
    p.is_file().then_some(p)
}

/// A patch set shipped in `data/patches/`.
pub fn patches(name: &str) -> PathBuf {
    paths::data_dir()
        .join("patches")
        .join(format!("{name}.ti1"))
}
