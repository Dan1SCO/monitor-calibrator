//! The monitor library (`data/library/`): models, the real panels behind them, and the colorimeter corrections that
//! fit each panel. A screen is found by its EDID (vendor letters and product code) or, when the library has no code
//! for it, by its model name; a built-in screen by the computer's own name. Everything the lookup needs, such as
//! which panel family means which correction file, is in `data/library/*.toml`, not in code.
//!
//! Layout and schema: `data/library/README.md`. Projectors are not part of the kit.

use crate::paths;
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

pub fn dir() -> PathBuf {
    paths::data_dir().join("library")
}

/// Folder of the library's correction files.
pub fn ccss_dir() -> PathBuf {
    dir().join("ccss")
}

/// The correction files of a kind the kit leaves out (`exclude_ccss_prefix` in the rules file at `rules_file`):
/// is this file name one of them? A rules file that cannot be read excludes nothing.
pub fn ccss_excluded(rules_file: &Path, name: &str) -> bool {
    fs::read_to_string(rules_file)
        .ok()
        .and_then(|t| toml::from_str::<Rules>(&t).ok())
        .is_some_and(|r| r.exclude_ccss_prefix.iter().any(|p| name.starts_with(p)))
}

/// The correction files the kit uses: everything in the library's correction folder except the excluded kinds.
pub fn ccss_files() -> Vec<PathBuf> {
    let rules = dir().join("rules.toml");
    let Ok(rd) = fs::read_dir(ccss_dir()) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| ccss_excluded(&rules, &n.to_string_lossy()))
        })
        .collect();
    v.sort();
    v
}

// Files as the library writes them.

#[derive(Debug, Deserialize)]
struct RawEdid {
    pnp: String,
    product: toml::Value,
}

#[derive(Debug, Default, Deserialize)]
struct RawModel {
    #[serde(default)]
    brand: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    edid: Vec<RawEdid>,
    #[serde(default)]
    panel: String,
    size_in: Option<toml::Value>,
    resolution: Option<toml::Value>,
    max_hz: Option<toml::Value>,
    year: Option<toml::Value>,
    srgb_mode: Option<String>,
    #[serde(default)]
    modes_locking_colour: Vec<String>,
    #[serde(default)]
    measure_off: Vec<MeasureOff>,
    ddc: Option<String>,
    factory_calibrated: Option<bool>,
    /// An NVIDIA G-SYNC module inside the monitor.
    gsync_module: Option<bool>,
    /// A model on which some automatic DDC write is known to have left a factory or burn-in mode.
    factory_mode_history: Option<bool>,
    notes: Option<String>,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    unverified: Vec<String>,
    tv: Option<toml::Value>,
    /// How this model keeps what the kit sets on it (`data/persist.toml` describes the strategies).
    persist: Option<crate::persist::Spec>,
}

/// A feature to switch off while measuring, and where in the menu it is.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MeasureOff {
    #[serde(default)]
    pub feature: String,
    #[serde(default)]
    pub osd_path: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawPanel {
    maker: Option<String>,
    #[serde(default)]
    tech: String,
    #[serde(default)]
    backlight: String,
    #[serde(default)]
    gamut: String,
    native_contrast: Option<String>,
    ccss_family: Option<String>,
    #[serde(default)]
    ccss_files: Vec<String>,
    #[serde(default)]
    ccss_sources: Vec<String>,
    #[serde(default)]
    traps: Vec<String>,
    #[serde(default)]
    sources: Vec<String>,
    /// How monitors on this panel keep what the kit sets (a model's own `persist` beats it).
    persist: Option<crate::persist::Spec>,
}

// The library in memory.

/// One marketing model. `slug` is `<brand folder>/<file name>`, for example `msi/mpg-271qr-x50`.
#[derive(Debug, Clone)]
pub struct Model {
    pub slug: String,
    pub brand: String,
    pub model: String,
    pub aliases: Vec<String>,
    /// EDID vendor letters and product code, as the library lists them (a candidate list: sister models share codes).
    pub ids: Vec<(String, u16)>,
    pub panel: String,
    pub size_in: Option<String>,
    pub resolution: Option<String>,
    pub max_hz: Option<String>,
    pub year: Option<String>,
    pub srgb_mode: Option<String>,
    pub modes_locking_colour: Vec<String>,
    pub measure_off: Vec<MeasureOff>,
    pub ddc: Option<String>,
    pub factory_calibrated: Option<bool>,
    /// A G-SYNC module or a factory-mode history: automatic DDC writes only to codes verified on this model.
    pub ddc_verified_only: bool,
    pub notes: Option<String>,
    pub sources: Vec<String>,
    pub unverified: Vec<String>,
    /// A television: never matched to a computer screen (TV mode lists these).
    pub is_tv: bool,
    /// The `[tv]` section of a television's file (menus, picture mode, range and 4:4:4 notes).
    pub tv: Option<toml::Value>,
    /// The model's `[persist]` section, when it has one.
    pub persist: Option<crate::persist::Spec>,
    /// Model codes (letters and digits together, at least five characters) found in the name and aliases; two
    /// screens with a code in common are the same model.
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Panel {
    pub id: String,
    pub maker: Option<String>,
    pub tech: String,
    pub backlight: String,
    pub gamut: String,
    pub native_contrast: Option<String>,
    /// The generic spectral family (QD-OLED, WOLED, WLED, PFS_Phosphor, RG_Phosphor, QD-LED).
    pub family: Option<String>,
    /// Correction files in `data/library/ccss/`, best first.
    pub ccss_files: Vec<String>,
    pub ccss_sources: Vec<String>,
    /// Things that break a reading on this panel, in the library's words.
    pub traps: Vec<String>,
    pub sources: Vec<String>,
    /// The panel's `[persist]` section, when it has one.
    pub persist: Option<crate::persist::Spec>,
}

/// The correction file the research chose for a model.
#[derive(Debug, Clone, Deserialize)]
pub struct Pick {
    pub model: String,
    pub hash: String,
    pub file: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub confidence: String,
    #[serde(default)]
    pub sibling: bool,
    #[serde(default)]
    pub alternatives: Vec<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
struct PicksFile {
    #[serde(default)]
    pick: Vec<Pick>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TechOverride {
    pub panel_prefix: String,
    pub tech: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrapRule {
    pub flag: String,
    #[serde(default)]
    pub panel_text: Vec<String>,
    #[serde(default)]
    pub feature_text: Vec<String>,
    #[serde(default)]
    pub gamut_text: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BuiltInRule {
    pub computer_contains: String,
    pub model: String,
    #[serde(default)]
    pub also_contains_any: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InferRule {
    pub tech: String,
    #[serde(default)]
    pub red_x_min: f64,
    #[serde(default)]
    pub green_y_min: f64,
}

#[derive(Debug, Default, Deserialize)]
pub struct Rules {
    /// Correction files whose name starts with one of these are left out of the kit.
    #[serde(default)]
    pub exclude_ccss_prefix: Vec<String>,
    #[serde(default)]
    pub family_tech: BTreeMap<String, String>,
    #[serde(default)]
    pub tech_override: Vec<TechOverride>,
    #[serde(default)]
    pub trap: Vec<TrapRule>,
    #[serde(default)]
    pub built_in: Vec<BuiltInRule>,
    #[serde(default)]
    pub infer: Vec<InferRule>,
    /// Screens under this size that nothing else matches get one generic small-screen model.
    #[serde(default)]
    pub small_display: Option<SmallDisplay>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SmallDisplay {
    pub max_inches: f64,
    pub model: String,
    /// Models on these panels (a Dell portable, a travel monitor) have no setting the kit can change either: their
    /// correction is a curve this computer applies, whatever the screen's size.
    #[serde(default)]
    pub curve_only_panels: Vec<String>,
}

/// The yes/no flags of what can spoil a reading on this screen.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct TrapFlags {
    #[serde(default)]
    pub oled_dims_static: bool,
    #[serde(default)]
    pub local_dimming: bool,
    #[serde(default)]
    pub needs_gamut_clamp: bool,
}

#[derive(Debug, Default)]
pub struct Library {
    pub models: Vec<Model>,
    pub panels: BTreeMap<String, Panel>,
    pub picks: Vec<Pick>,
    pub rules: Rules,
    /// One plain line for each file that could not be read (named, so the typo is found). One bad file never hides
    /// the others.
    pub bad: Vec<String>,
}

/// Letters and digits only, upper case.
fn squash(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Model codes in a name: words that mix letters and digits and are at least five characters ("271QR", "PG27AQN").
pub fn model_codes(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .map(squash)
        .filter(|w| {
            w.len() >= 5
                && w.chars().any(|c| c.is_ascii_digit())
                && w.chars().any(|c| c.is_ascii_alphabetic())
        })
        .collect()
}

/// A product code as the library writes it: "0x3CF4" or decimal. Anything else ("not found") is no code.
fn parse_product(v: &toml::Value) -> Option<u16> {
    match v {
        toml::Value::Integer(n) => u16::try_from(*n).ok(),
        toml::Value::String(s) => {
            let s = s.trim();
            match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                Some(h) => u16::from_str_radix(h, 16).ok(),
                None => s.parse().ok(),
            }
        }
        _ => None,
    }
}

fn text_of(v: &Option<toml::Value>) -> Option<String> {
    v.as_ref().map(|v| match v {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

fn toml_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            toml_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "toml")
            && !p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('_'))
        {
            out.push(p);
        }
    }
}

impl Library {
    /// Read the whole library. A missing library folder gives an empty one (the kit then works from its own
    /// monitor files), not an error.
    pub fn load() -> Library {
        let mut lib = Library::default();
        let root = dir();
        if !root.is_dir() {
            return lib;
        }
        lib.rules = read_toml(&root.join("rules.toml")).unwrap_or_else(|e| {
            lib.bad.push(format!("{e:#}"));
            Rules::default()
        });
        match read_toml::<PicksFile>(&root.join("picks.toml")) {
            Ok(p) => lib.picks = p.pick,
            Err(e) => lib.bad.push(format!("{e:#}")),
        }
        let mut files = Vec::new();
        toml_files(&root.join("panels"), &mut files);
        for p in &files {
            let id = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            match read_toml::<RawPanel>(p) {
                Ok(r) => {
                    lib.panels.insert(
                        id.clone(),
                        Panel {
                            id,
                            maker: r.maker,
                            tech: r.tech,
                            backlight: r.backlight,
                            gamut: r.gamut,
                            native_contrast: r.native_contrast,
                            family: r.ccss_family,
                            ccss_files: r
                                .ccss_files
                                .iter()
                                .map(|f| f.strip_prefix("ccss/").unwrap_or(f).to_string())
                                .collect(),
                            ccss_sources: r.ccss_sources,
                            traps: r.traps,
                            sources: r.sources,
                            persist: r.persist,
                        },
                    );
                }
                Err(e) => lib.bad.push(format!("{e:#}")),
            }
        }
        let mut files = Vec::new();
        let models_dir = root.join("models");
        toml_files(&models_dir, &mut files);
        for p in &files {
            let slug = p
                .strip_prefix(&models_dir)
                .unwrap_or(p)
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            match read_toml::<RawModel>(p) {
                Ok(r) => lib.models.push(Model::from_raw(slug, r)),
                Err(e) => lib.bad.push(format!("{e:#}")),
            }
        }
        lib
    }

    /// Whether a screen of this diagonal is a small display (a portable or an 8-inch HDMI screen).
    pub fn is_small(&self, inches: Option<f64>) -> bool {
        match (&self.rules.small_display, inches) {
            (Some(s), Some(i)) => i < s.max_inches,
            _ => false,
        }
    }

    /// Whether this model's correction is only a curve this computer applies (its panel is on the list in `rules.toml`).
    pub fn is_curve_only(&self, slug: &str) -> bool {
        let (Some(s), Some(m)) = (&self.rules.small_display, self.model(slug)) else {
            return false;
        };
        s.curve_only_panels.contains(&m.panel)
    }

    /// The generic model for a small display that nothing else matched.
    pub fn small_fallback(&self, inches: Option<f64>) -> Option<&Model> {
        if !self.is_small(inches) {
            return None;
        }
        self.model(&self.rules.small_display.as_ref()?.model)
    }

    /// Every television in the library (TV mode's list), by brand then model.
    pub fn tv_models(&self) -> Vec<&Model> {
        let mut v: Vec<&Model> = self.models.iter().filter(|m| m.is_tv).collect();
        v.sort_by(|a, b| (&a.brand, &a.model).cmp(&(&b.brand, &b.model)));
        v
    }

    pub fn model(&self, slug: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.slug == slug)
    }

    pub fn panel_of(&self, m: &Model) -> Option<&Panel> {
        self.panels.get(&m.panel)
    }

    pub fn pick_for(&self, slug: &str) -> Option<&Pick> {
        self.picks.iter().find(|p| p.model == slug)
    }

    /// The kit's panel type for a panel: a rule on the panel's id first, then its spectral family.
    pub fn tech_of(&self, p: &Panel) -> Option<String> {
        self.rules
            .tech_override
            .iter()
            .find(|o| p.id.starts_with(&o.panel_prefix))
            .map(|o| o.tech.clone())
            .or_else(|| {
                p.family
                    .as_ref()
                    .and_then(|f| self.rules.family_tech.get(f).cloned())
            })
    }

    /// The trap flags of a model, from the rules in `rules.toml` read against its panel and the features it says
    /// to switch off.
    pub fn traps_of(&self, m: &Model, p: Option<&Panel>) -> TrapFlags {
        // Whole words only, ignoring case and punctuation: "ABL" is not found inside "variable".
        let norm = |s: &str| {
            let words: Vec<String> = s
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(str::to_lowercase)
                .collect();
            format!(" {} ", words.join(" "))
        };
        let has = |hay: &str, words: &[String]| {
            let h = norm(hay);
            words.iter().any(|w| h.contains(&norm(w)))
        };
        let panel_text = p.map_or(String::new(), |p| {
            format!("{} {} {}", p.tech, p.backlight, p.traps.join(" "))
        });
        let gamut = p.map_or("", |p| p.gamut.as_str());
        let features = m
            .measure_off
            .iter()
            .map(|f| f.feature.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let mut flags = TrapFlags::default();
        for r in &self.rules.trap {
            let on = has(&panel_text, &r.panel_text)
                || has(&features, &r.feature_text)
                || has(gamut, &r.gamut_text);
            match r.flag.as_str() {
                "oled_dims_static" => flags.oled_dims_static |= on,
                "local_dimming" => flags.local_dimming |= on,
                "needs_gamut_clamp" => flags.needs_gamut_clamp |= on,
                _ => {}
            }
        }
        flags
    }

    /// Models (not televisions) a screen could be, best first: an exact EDID code first, sister models sorted by how
    /// well their name fits; then, when the library lists no code for the screen, a model whose name fits.
    pub fn identify(
        &self,
        vendor: Option<&str>,
        product: Option<u16>,
        names: &[&str],
        computer: &str,
    ) -> Vec<&Model> {
        let want: Vec<String> = names.iter().flat_map(|n| model_codes(n)).collect();
        let fit = |m: &Model| m.codes.iter().filter(|c| want.contains(c)).count();
        let live = self.models.iter().filter(|m| !m.is_tv);
        if !computer.is_empty() {
            let c = computer.to_lowercase();
            for r in &self.rules.built_in {
                let ok = c.contains(&r.computer_contains.to_lowercase())
                    && (r.also_contains_any.is_empty()
                        || r.also_contains_any
                            .iter()
                            .any(|w| c.contains(&w.to_lowercase())));
                if ok && let Some(m) = self.model(&r.model) {
                    return vec![m];
                }
            }
        }
        if let (Some(v), Some(p)) = (vendor, product) {
            let mut exact: Vec<&Model> = live
                .clone()
                .filter(|m| m.ids.iter().any(|(mv, mp)| mv == v && *mp == p))
                .collect();
            if !exact.is_empty() {
                exact.sort_by_key(|m| std::cmp::Reverse(fit(m)));
                return exact;
            }
        }
        let mut named: Vec<&Model> = live.filter(|m| fit(m) > 0).collect();
        named.sort_by_key(|m| std::cmp::Reverse(fit(m)));
        named
    }

    /// A guess of the panel type from the primaries an EDID reports, by the rules in `rules.toml`.
    pub fn infer_tech(&self, primaries: &[[f64; 2]; 3]) -> Option<String> {
        self.rules
            .infer
            .iter()
            .find(|r| primaries[0][0] >= r.red_x_min && primaries[1][1] >= r.green_y_min)
            .map(|r| r.tech.clone())
    }
}

impl Model {
    fn from_raw(slug: String, r: RawModel) -> Model {
        let mut codes = model_codes(&r.model);
        for a in &r.aliases {
            codes.extend(model_codes(a));
        }
        codes.sort();
        codes.dedup();
        Model {
            is_tv: r.tv.is_some() || slug.contains("-tv/"),
            tv: r.tv,
            slug,
            brand: r.brand,
            model: r.model,
            aliases: r.aliases,
            ids: r
                .edid
                .iter()
                .filter_map(|e| Some((e.pnp.trim().to_uppercase(), parse_product(&e.product)?)))
                .collect(),
            panel: r.panel,
            size_in: text_of(&r.size_in),
            resolution: text_of(&r.resolution),
            max_hz: text_of(&r.max_hz),
            year: text_of(&r.year),
            srgb_mode: r.srgb_mode,
            modes_locking_colour: r.modes_locking_colour,
            measure_off: r.measure_off,
            ddc: r.ddc,
            factory_calibrated: r.factory_calibrated,
            ddc_verified_only: r.gsync_module == Some(true) || r.factory_mode_history == Some(true),
            notes: r.notes,
            sources: r.sources,
            unverified: r.unverified,
            persist: r.persist,
            codes,
        }
    }
}

/// Every problem in the library data that the loader can see: a model whose panel file is missing, a pick whose
/// model or file is missing, a correction file a panel lists that is not there. One plain line each.
pub fn problems(lib: &Library) -> Vec<String> {
    let mut out = lib.bad.clone();
    let ccss = ccss_dir();
    for m in lib.models.iter().filter(|m| !m.is_tv) {
        if !lib.panels.contains_key(&m.panel) {
            out.push(format!("{}: panel {} has no file", m.slug, m.panel));
        }
    }
    for p in &lib.picks {
        if lib.model(&p.model).is_none() {
            out.push(format!("pick {}: no such model", p.model));
        }
        if !ccss.join(&p.file).is_file() {
            out.push(format!("pick {}: file {} is not there", p.model, p.file));
        }
    }
    for p in lib.panels.values() {
        for f in &p.ccss_files {
            if !ccss.join(f).is_file() {
                out.push(format!("panel {}: correction file {f} is not there", p.id));
            }
        }
    }
    out
}
