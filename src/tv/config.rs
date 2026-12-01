//! `data/tv.toml` and `data/patterns.toml`: everything about television brands and the pattern pack that is not code.

use crate::{data::read_toml, paths};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Session {
    pub order: Vec<String>,
    pub verify_backup: bool,
    pub inputs: Vec<String>,
    pub default_input: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Keys {
    #[serde(default)]
    pub allowed: Vec<String>,
    #[serde(default)]
    pub sony: BTreeMap<String, String>,
    #[serde(default)]
    pub samsung: BTreeMap<String, String>,
}

/// One request to a TV, as a template. Which fields matter depends on `call` (ssap, luna, rest, rpc, adb).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Call {
    pub call: String,
    pub uri: Option<String>,
    pub payload: Option<String>,
    pub target: Option<String>,
    pub params: Option<String>,
    pub service: Option<String>,
    pub method: Option<String>,
    pub version: Option<String>,
    /// Where the answer is, as a dotted path (numbers index a list).
    pub pick: Option<String>,
    pub strip_prefix: Option<String>,
    #[serde(default)]
    pub on: Vec<String>,
    #[serde(default)]
    pub on_then: Vec<String>,
    #[serde(default)]
    pub off: Vec<String>,
    #[serde(default)]
    pub off_then: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Recipe {
    pub read: Option<Call>,
    pub write: Option<Call>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Info {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub call: Call,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ContextRead {
    pub id: String,
    pub read: Call,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Setting {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub group: String,
    /// num, enum, switch or list.
    pub kind: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
    #[serde(default)]
    pub values: Vec<String>,
    /// Not seen on a real TV yet: written only after a read on this TV found it.
    #[serde(default)]
    pub unverified: bool,
    /// Nothing to read back: the state is what this program last sent.
    #[serde(default)]
    pub shadow: bool,
    /// A shadow switch that counts as on until this program turns it off (the ADB link: open as soon as it is used).
    #[serde(default)]
    pub shadow_on: bool,
    /// The TV answers a number as text.
    #[serde(default)]
    pub string: bool,
    pub recipe: String,
    pub key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Guided {
    pub id: String,
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SetTo {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cleanup {
    pub id: String,
    /// machine (the program does it through the engine or ADB) or guided (the person does it on the TV).
    pub how: String,
    pub text: String,
    pub check: Option<String>,
    pub set: Option<SetTo>,
    #[serde(default)]
    pub adb: Vec<String>,
    pub only_if: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Gate {
    pub calibration_uri: Option<String>,
    #[serde(default)]
    pub calibration_allow_prefix: Vec<String>,
    #[serde(default)]
    pub luna_targets: Vec<String>,
    #[serde(default)]
    pub luna_categories: Vec<String>,
    #[serde(default)]
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct App {
    pub package: String,
    pub activity: Option<String>,
    pub apk: Option<String>,
    pub folder: Option<String>,
    pub build: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Brand {
    pub name: String,
    pub library_brand: Vec<String>,
    pub protocol: String,
    pub port_plain: Option<u16>,
    pub port_tls: Option<u16>,
    pub port_old: Option<u16>,
    #[serde(default)]
    pub needs: Vec<String>,
    pub manifest: Option<String>,
    pub pairing: Option<String>,
    pub base: Option<String>,
    pub header_psk: Option<String>,
    pub adb_port: Option<u16>,
    /// A real TV may apply a change a moment after taking it: the read-back waits this long and tries this many times.
    #[serde(default)]
    pub read_back_delay_ms: u64,
    #[serde(default)]
    pub read_back_tries: u32,
    pub app: Option<App>,
    #[serde(default)]
    pub gate: Gate,
    #[serde(default)]
    pub recipe: BTreeMap<String, Recipe>,
    #[serde(default)]
    pub info: Vec<Info>,
    #[serde(default)]
    pub context: Vec<ContextRead>,
    #[serde(default)]
    pub setting: Vec<Setting>,
    #[serde(default)]
    pub guided: Vec<Guided>,
    #[serde(default)]
    pub cleanup: Vec<Cleanup>,
}

impl Brand {
    pub fn setting(&self, id: &str) -> Option<&Setting> {
        self.setting.iter().find(|s| s.id == id)
    }

    pub fn call_of(&self, s: &Setting, write: bool) -> Option<&Call> {
        let r = self.recipe.get(&s.recipe)?;
        if write {
            r.write.as_ref()
        } else {
            r.read.as_ref()
        }
    }

    /// Whether the engine may ever change this setting.
    pub fn writable(&self, s: &Setting) -> bool {
        self.call_of(s, true).is_some()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub session: Session,
    pub keys: Keys,
    pub brand: BTreeMap<String, Brand>,
}

pub fn config() -> Result<Config> {
    let c: Config = read_toml(&paths::data_dir().join("tv.toml"))?;
    // A setting that names a recipe the brand does not have is a data mistake: say so now, not on the TV.
    for (b, br) in &c.brand {
        for s in &br.setting {
            let ok = br.recipe.contains_key(&s.recipe);
            if !ok {
                anyhow::bail!(
                    "tv.toml: {b} setting {} names the missing recipe {}",
                    s.id,
                    s.recipe
                );
            }
        }
    }
    Ok(c)
}

impl Config {
    pub fn brand_of(&self, library_brand: &str) -> Option<(&str, &Brand)> {
        let l = library_brand.to_lowercase();
        self.brand
            .iter()
            .find(|(_, b)| b.library_brand.iter().any(|x| l.contains(x.as_str())))
            .map(|(k, b)| (k.as_str(), b))
    }
}

// ---- patterns -------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct Window {
    pub percent: f64,
    pub argyll_default_width: f64,
    pub settle_ms: u64,
}

impl Window {
    /// The `dispread -P ho,vo,ss` scale that gives a window of `percent` of the screen area (see `patterns.toml`).
    pub fn argyll_scale(&self) -> f64 {
        (self.percent / 100.0).sqrt() / self.argyll_default_width
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Resolution {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Menu {
    pub name: String,
    pub points: Vec<f64>,
    /// Words in a library TV note that say this menu exists (lower case).
    #[serde(default)]
    pub needles: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Colour {
    pub name: String,
    pub rgb: [f64; 3],
}

#[derive(Debug, Clone, Deserialize)]
pub struct RangeCfg {
    /// Full-range codes read to tell a range mismatch.
    pub codes: Vec<u32>,
    /// A step counts as merged into black when it is less than this share of what it should add.
    pub crush_share: f64,
    /// Black above this share of white means blacks are lifted.
    pub lift_share: f64,
    pub bars_dark: Vec<u32>,
    pub bars_light: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Chroma {
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub stripe_px: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Video {
    pub tools: Vec<String>,
    pub seconds_per_step: f64,
    pub fps: u32,
    pub filter: String,
    pub encode: Vec<String>,
    /// The colour patch decoded back for the check, and what the codes must be (video range, BT.709).
    pub check_colour: String,
    pub check_tolerance: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bands {
    /// Percent of colour error that still counts as right, a little, some, a lot.
    pub right: f64,
    pub little: f64,
    pub some: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Meter {
    pub bands: Bands,
    /// Luminance error (percent of the expected) at which the arrows also say brighter or darker.
    pub luminance_pct: f64,
    pub gamma: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GuideCfg {
    /// A short note in brackets that holds one of these (lower case) is a source, not something to read.
    #[serde(default)]
    pub source_words: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Patterns {
    #[serde(default)]
    pub guide: GuideCfg,
    pub window: Window,
    pub folder: String,
    pub default_resolution: String,
    pub resolution: Vec<Resolution>,
    pub menu: BTreeMap<String, Menu>,
    pub colour: Vec<Colour>,
    pub range: RangeCfg,
    pub chroma: Chroma,
    pub video: Video,
    pub meter: Meter,
}

pub fn patterns() -> Result<Patterns> {
    read_toml(&paths::data_dir().join("patterns.toml")).context("patterns.toml")
}
