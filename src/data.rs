//! The data files the generic code reads: tools, targets, monitors, panel types, known models, UI text.
//! New monitors and presets are added by adding data, with no rebuild.

use crate::{
    display::Display,
    library::{self, Library, MeasureOff, Model, Panel},
    naming, paths,
};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn read_toml<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let text =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("cannot parse {}", path.display()))
}

// tools.toml.

#[derive(Debug, Deserialize)]
pub struct ToolsFile {
    pub argyll: ArgyllPins,
    pub ffmpeg: FfmpegPins,
}

#[derive(Debug, Deserialize)]
pub struct FfmpegPins {
    pub version: String,
    pub licence_url: String,
    pub source_url: String,
    pub build_url: String,
    pub package: Vec<FfmpegPackage>,
}

/// One pinned ffmpeg archive: which of its files go where under `tools/<platform>/`.
#[derive(Debug, Deserialize)]
pub struct FfmpegPackage {
    pub platform: String,
    pub url: String,
    pub sha256: String,
    /// Path inside the archive (top folder removed) to the name under `tools/<platform>/`.
    pub files: std::collections::BTreeMap<String, String>,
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

// targets.toml.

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

// The monitor records: library + the kit's own monitors/*.toml.

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Traps {
    #[serde(default)]
    pub oled_dims_static: bool,
    #[serde(default)]
    pub local_dimming: bool,
    #[serde(default)]
    pub needs_gamut_clamp: bool,
}

/// The kit's own findings about one monitor, written in `data/monitors/*.toml`: what was checked on real hardware
/// (which DDC codes work, the gain range, the menu steps). It is laid over the library record named by `library`;
/// anything it states wins over the library. A file with no `library` and no match stands on its own.
#[derive(Debug, Deserialize)]
struct Overlay {
    /// Library id (`<brand>/<model>`) this file adds to.
    library: Option<String>,
    name: Option<String>,
    /// An EDID the library does not list for this model (added to its codes).
    vendor: Option<String>,
    product: Option<u16>,
    panel_tech: Option<String>,
    colour_space_modes: Option<Vec<String>>,
    /// A correction file in `data/ccss/` or `data/library/ccss/` that beats the library's pick.
    ccss: Option<String>,
    ddc_allowed: Option<Vec<u8>>,
    /// "verified_only" or "standard"; beats the library's G-SYNC and factory-mode marks.
    ddc_writes: Option<String>,
    /// Codes written and read back on this model by the kit (the only ones a verified-only monitor gets).
    ddc_verified: Option<Vec<u8>>,
    gsync_module: Option<bool>,
    osd_steps_by_hand: Option<Vec<String>>,
    gain_nominal: Option<u32>,
    gains_need_preset: Option<u32>,
    /// What was found on the owner's unit about keeping settings (beats the library and the brand default).
    persist: Option<crate::persist::Spec>,
    #[serde(default)]
    traps: OverlayTraps,
}

#[derive(Debug, Default, Deserialize)]
struct OverlayTraps {
    oled_dims_static: Option<bool>,
    local_dimming: Option<bool>,
    needs_gamut_clamp: Option<bool>,
}

/// Everything the program knows about one kind of screen: the library's facts, with the kit's findings on top.
#[derive(Debug, Clone, Default)]
pub struct MonitorFile {
    /// Library id, empty for a record that is only in `data/monitors/`.
    pub slug: String,
    /// The friendly name people see (`data/naming.toml`, else "<brand> <model>").
    pub name: String,
    pub brand: String,
    /// The library's name for the model.
    pub model: String,
    /// EDID vendor letters and product code, every one the screen may report.
    pub ids: Vec<(String, u16)>,
    /// Model codes that tell two names apart (see `library::model_codes`).
    pub codes: Vec<String>,
    pub panel_id: Option<String>,
    /// The kit's panel type: a key of `data/ccss/panel-types.toml`. Empty when unknown.
    pub panel_tech: String,
    pub colour_space_modes: Vec<String>,
    /// A correction file the kit names itself; it beats the library's.
    pub ccss: Option<String>,
    /// The library's correction files, the research pick first (in `data/library/ccss/`).
    pub ccss_library: Vec<String>,
    /// Why the first of `ccss_library` was chosen, and how sure that is.
    pub pick_note: Option<String>,
    /// Standard codes this monitor may be written with (narrows the program's own list).
    pub ddc_allowed: Option<Vec<u8>>,
    /// Automatic DDC writes only to `ddc_verified` (a G-SYNC module or a factory-mode history; see safe-change.toml).
    pub ddc_verified_only: bool,
    pub ddc_verified: Vec<u8>,
    /// Text keys of menu steps done by hand, in order.
    pub osd_steps_by_hand: Vec<String>,
    /// The value of the red, green and blue gains (0x16, 0x18, 0x1A) that counts as normal. The white loop never sets
    /// a gain above this or above the value it started with, whichever is higher.
    pub gain_nominal: Option<u32>,
    /// The colour preset (0x14) the monitor must be in for the gains to do anything (its "User" mode).
    pub gains_need_preset: Option<u32>,
    /// How this monitor keeps what the kit sets on it: the panel's, then the model's, then the kit's own findings
    /// laid over it (the brand default and what the power test learned are applied on top, `persist::resolve`).
    pub persist: crate::persist::Spec,
    pub traps: Traps,
    pub measure_off: Vec<MeasureOff>,
    pub srgb_mode: Option<String>,
    pub factory_calibrated: Option<bool>,
    /// What the library knows about DDC on this model (often unverified).
    pub ddc_note: Option<String>,
    pub sources: Vec<String>,
}

impl MonitorFile {
    /// The codes the monitor writer may use: the data file's narrowing, and on a verified-only monitor nothing beyond
    /// the codes verified on this model (none when none are).
    pub fn write_codes(&self) -> Option<Vec<u8>> {
        if !self.ddc_verified_only {
            return self.ddc_allowed.clone();
        }
        Some(
            self.ddc_verified
                .iter()
                .copied()
                .filter(|c| self.ddc_allowed.as_ref().is_none_or(|a| a.contains(c)))
                .collect(),
        )
    }

    fn from_model(lib: &Library, nm: &naming::Naming, m: &Model) -> MonitorFile {
        let panel = lib.panel_of(m);
        let pick = lib.pick_for(&m.slug);
        let mut ccss_library: Vec<String> = pick.iter().map(|p| p.file.clone()).collect();
        for f in panel.iter().flat_map(|p| p.ccss_files.iter()) {
            if !ccss_library.contains(f) {
                ccss_library.push(f.clone());
            }
        }
        MonitorFile {
            slug: m.slug.clone(),
            name: nm.friendly(&m.slug, &m.brand, &m.model),
            brand: m.brand.clone(),
            model: m.model.clone(),
            ids: m.ids.clone(),
            codes: m.codes.clone(),
            panel_id: panel.map(|p| p.id.clone()),
            panel_tech: panel.and_then(|p| lib.tech_of(p)).unwrap_or_default(),
            colour_space_modes: Vec::new(),
            ccss: None,
            ccss_library,
            pick_note: pick.map(|p| {
                format!(
                    "{} (confidence {}{})",
                    p.note,
                    p.confidence,
                    if p.sibling {
                        ", a sister model's file"
                    } else {
                        ""
                    }
                )
            }),
            ddc_allowed: None,
            ddc_verified_only: m.ddc_verified_only,
            ddc_verified: Vec::new(),
            osd_steps_by_hand: Vec::new(),
            gain_nominal: None,
            gains_need_preset: None,
            persist: m
                .persist
                .clone()
                .unwrap_or_default()
                .over(&panel.and_then(|p| p.persist.clone()).unwrap_or_default()),
            traps: {
                let t = lib.traps_of(m, panel);
                Traps {
                    oled_dims_static: t.oled_dims_static,
                    local_dimming: t.local_dimming,
                    needs_gamut_clamp: t.needs_gamut_clamp,
                }
            },
            measure_off: m.measure_off.clone(),
            srgb_mode: m.srgb_mode.clone(),
            factory_calibrated: m.factory_calibrated,
            ddc_note: m.ddc.clone(),
            sources: m.sources.clone(),
        }
    }

    fn apply(&mut self, o: Overlay) {
        if let Some(n) = o.name {
            self.name = n;
        }
        if let (Some(v), Some(p)) = (o.vendor, o.product)
            && !self.ids.iter().any(|(a, b)| *a == v && *b == p)
        {
            self.ids.push((v, p));
        }
        if let Some(t) = o.panel_tech {
            self.panel_tech = t;
        }
        if let Some(c) = o.colour_space_modes {
            self.colour_space_modes = c;
        }
        if o.ccss.is_some() {
            self.ccss = o.ccss;
        }
        if o.ddc_allowed.is_some() {
            self.ddc_allowed = o.ddc_allowed;
        }
        if o.gsync_module == Some(true) {
            self.ddc_verified_only = true;
        }
        match o.ddc_writes.as_deref() {
            Some("verified_only") => self.ddc_verified_only = true,
            Some("standard") => self.ddc_verified_only = false,
            _ => {}
        }
        if let Some(v) = o.ddc_verified {
            self.ddc_verified = v;
        }
        if let Some(s) = o.osd_steps_by_hand {
            self.osd_steps_by_hand = s;
        }
        if o.gain_nominal.is_some() {
            self.gain_nominal = o.gain_nominal;
        }
        if o.gains_need_preset.is_some() {
            self.gains_need_preset = o.gains_need_preset;
        }
        if let Some(p) = o.persist {
            self.persist = p.over(&self.persist);
        }
        if let Some(v) = o.traps.oled_dims_static {
            self.traps.oled_dims_static = v;
        }
        if let Some(v) = o.traps.local_dimming {
            self.traps.local_dimming = v;
        }
        if let Some(v) = o.traps.needs_gamut_clamp {
            self.traps.needs_gamut_clamp = v;
        }
    }
}

/// The shared library, read once.
pub fn library() -> &'static Library {
    static LIB: std::sync::OnceLock<Library> = std::sync::OnceLock::new();
    LIB.get_or_init(Library::load)
}

/// Every record that can be built (library models that are screens, plus the kit's own files), and one plain line for
/// each file that cannot be read (named, so the typo is found). One bad file never hides the others.
pub fn monitors() -> Result<(Vec<MonitorFile>, Vec<String>)> {
    let lib = library();
    let nm = naming::Naming::load();
    let mut bad = library::problems(lib);
    let mut out: Vec<MonitorFile> = lib
        .models
        .iter()
        .filter(|m| !m.is_tv)
        .map(|m| MonitorFile::from_model(lib, &nm, m))
        .collect();
    let dir = paths::data_dir().join("monitors");
    for e in fs::read_dir(&dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let p = e?.path();
        if !p.extension().is_some_and(|x| x == "toml") {
            continue;
        }
        let o: Overlay = match read_toml(&p) {
            Ok(o) => o,
            Err(e) => {
                bad.push(format!("{e:#}"));
                continue;
            }
        };
        let at = o
            .library
            .as_deref()
            .and_then(|s| out.iter().position(|m| m.slug == s));
        if o.library.is_some() && at.is_none() {
            bad.push(format!(
                "{}: no library model called {}",
                p.display(),
                o.library.as_deref().unwrap_or_default()
            ));
        }
        match at {
            Some(i) => out[i].apply(o),
            None => {
                let mut m = MonitorFile {
                    name: o.name.clone().unwrap_or_default(),
                    ..MonitorFile::default()
                };
                m.apply(o);
                out.push(m);
            }
        }
    }
    Ok((out, bad))
}

/// The codes the monitor writer may use for a screen: its record's [`MonitorFile::write_codes`], and on a monitor whose
/// capability string carries a G-SYNC module's mark (`[verified_only] caps_contains` in `safe-change.toml`) only
/// the record's verified codes, or none without a record.
pub fn write_codes_for(m: Option<&MonitorFile>, caps_raw: Option<&str>) -> Option<Vec<u8>> {
    #[derive(Default, Deserialize)]
    struct File {
        #[serde(default)]
        verified_only: Marks,
    }
    #[derive(Default, Deserialize)]
    struct Marks {
        #[serde(default)]
        caps_contains: Vec<String>,
    }
    let marked = caps_raw.is_some_and(|raw| {
        let raw = raw.to_lowercase();
        read_toml::<File>(&paths::data_dir().join("safe-change.toml"))
            .unwrap_or_default()
            .verified_only
            .caps_contains
            .iter()
            .any(|k| !k.is_empty() && raw.contains(&k.to_lowercase()))
    });
    match m {
        Some(m) if marked && !m.ddc_verified_only => MonitorFile {
            ddc_verified_only: true,
            ..m.clone()
        }
        .write_codes(),
        Some(m) => m.write_codes(),
        None if marked => Some(Vec::new()),
        None => None,
    }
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

/// The diagonal of a screen in inches, from its EDID.
pub fn display_inches(d: &Display) -> Option<f64> {
    let e = d.edid.as_ref()?;
    let (w, h) = (f64::from(e.width_cm), f64::from(e.height_cm));
    (w > 0.0).then(|| (w * w + h * h).sqrt() / 2.54)
}

#[derive(Debug, Default, Deserialize)]
struct CaptureRules {
    #[serde(default)]
    vendors: Vec<String>,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    no_physical_size: bool,
}

/// A capture device or dummy plug (`data/capture-devices.toml`): a source to check, not a screen to keep calibrated.
pub fn is_capture_device(d: &Display) -> bool {
    static RULES: std::sync::OnceLock<CaptureRules> = std::sync::OnceLock::new();
    let r = RULES.get_or_init(|| {
        read_toml(&paths::data_dir().join("capture-devices.toml")).unwrap_or_default()
    });
    let vendor = d.edid.as_ref().map(|e| e.vendor.to_uppercase());
    let name = d.name.to_lowercase();
    r.vendors
        .iter()
        .any(|v| vendor.as_deref() == Some(v.as_str()))
        || name
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| r.names.iter().any(|n| n == w))
        || (r.no_physical_size
            && !d.built_in
            && d.edid
                .as_ref()
                .is_some_and(|e| e.year > 0 && (e.width_cm == 0 || e.height_cm == 0)))
}

/// A portable or other small screen: its correction is a curve applied by this computer only.
pub fn is_small_display(d: &Display) -> bool {
    !d.built_in && library().is_small(display_inches(d))
}

/// The record for this display. Order: a record that lists the screen's EDID vendor and product (sister models that
/// share a code are told apart by how well their name fits the screen's name); then a built-in screen by the
/// computer's name; then a model name that fits. None: the screen is not in the kit and the person picks its kind.
pub fn monitor_for<'a>(files: &'a [MonitorFile], d: &Display) -> Option<&'a MonitorFile> {
    let lib = library();
    let (vendor, product) = d
        .edid
        .as_ref()
        .map_or((None, None), |e| (Some(e.vendor.as_str()), Some(e.product)));
    let edid_name = d.edid.as_ref().and_then(|e| e.name.as_deref());
    let names: Vec<&str> = [Some(d.name.as_str()), edid_name]
        .into_iter()
        .flatten()
        .collect();
    // The kit's own records first: they name the exact codes checked on hardware.
    let code_fit = |m: &MonitorFile| {
        let want: Vec<String> = names.iter().flat_map(|n| library::model_codes(n)).collect();
        m.codes.iter().filter(|c| want.contains(c)).count()
    };
    if let (Some(v), Some(p)) = (vendor, product) {
        let mut hits: Vec<&MonitorFile> = files
            .iter()
            .filter(|m| m.ids.iter().any(|(mv, mp)| mv == v && *mp == p))
            .collect();
        if !hits.is_empty() {
            hits.sort_by_key(|m| std::cmp::Reverse(code_fit(m)));
            return hits.first().copied();
        }
    }
    let found = lib.identify(vendor, product, &names, &d.computer);
    found
        .first()
        .copied()
        .or_else(|| lib.small_fallback(display_inches(d)))
        .and_then(|m| files.iter().find(|f| f.slug == m.slug))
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

/// A correction file by name: the kit's own folder first, then the library's.
fn find_ccss(name: &str) -> Option<PathBuf> {
    [
        paths::data_dir().join("ccss").join(name),
        library::ccss_dir().join(name),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Pick the colorimeter correction: the monitor's own file, then the library's pick and its panel's files, then the
/// panel type's, each only when the file is on the stick. None means no correction. [`ccss_missing`] names a file
/// that was asked for and is not there.
pub fn ccss_for(m: Option<&MonitorFile>, panels: &BTreeMap<String, PanelType>) -> Option<PathBuf> {
    let m = m?;
    m.ccss
        .iter()
        .chain(m.ccss_library.iter())
        .chain(panels.get(&m.panel_tech).map(|p| &p.ccss))
        .find_map(|n| find_ccss(n))
}

/// The correction file the kit names for a monitor (its own, else the library's pick) that is not on the stick.
pub fn ccss_missing(m: &MonitorFile) -> Option<String> {
    m.ccss
        .iter()
        .chain(m.ccss_library.first())
        .find(|n| find_ccss(n).is_none())
        .cloned()
}

// known-models.toml.

/// How a cited measurement becomes a score from 0 to 1: `1 - dE / worst_de`, using the greyscale dE when the source
/// gives one, else the average colour dE.
#[derive(Debug, Deserialize)]
struct Scoring {
    worst_de: f64,
}

/// One cited fact about how accurate a model is straight from the box. Never shown without its source.
#[derive(Debug, Clone, Deserialize)]
pub struct KnownModel {
    /// The name people see in "where this comes from".
    pub model: String,
    /// The library id this fact is about; the screen's record is matched on it.
    #[serde(default)]
    pub library: Option<String>,
    /// Text found in a screen's name, for a model the library does not hold.
    #[serde(default)]
    pub name_contains: Option<String>,
    /// Worked out from the dE numbers by the file's `[scoring]` rule, unless the entry states one itself.
    #[serde(default)]
    pub accuracy_score: Option<f64>,
    #[serde(default)]
    pub greyscale_de: Option<f64>,
    #[serde(default)]
    pub colour_de_avg: Option<f64>,
    #[serde(default)]
    pub colour_de_max: Option<f64>,
    /// Colour temperature the reviewer measured for white, in kelvin.
    #[serde(default)]
    pub white_k: Option<f64>,
    pub factory_calibrated: bool,
    /// The meter and software the reviewer used, as they stated it.
    #[serde(default)]
    pub instrument: Option<String>,
    /// Where the fact comes from. A model without one is never loaded.
    pub source: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct KnownFile {
    scoring: Option<Scoring>,
    #[serde(default)]
    model: Vec<KnownModel>,
}

pub fn known_models() -> Result<Vec<KnownModel>> {
    let f: KnownFile = read_toml(&paths::data_dir().join("known-models.toml"))?;
    let worst = f.scoring.map_or(6.0, |s| s.worst_de);
    Ok(f.model
        .into_iter()
        .filter(|m| !m.source.trim().is_empty())
        .map(|mut m| {
            if m.accuracy_score.is_none() {
                m.accuracy_score = m
                    .greyscale_de
                    .or(m.colour_de_avg)
                    .map(|de| (1.0 - de / worst).clamp(0.0, 1.0));
            }
            m
        })
        .collect())
}

/// The cited facts about a screen: by its library record first, then by a name found in its name. The first entry in
/// the file that fits is the one that scores it; the others are shown as further sources.
pub fn known_for<'a>(
    known: &'a [KnownModel],
    monitor: Option<&MonitorFile>,
    display_name: &str,
) -> Vec<&'a KnownModel> {
    let name = display_name.to_lowercase();
    known
        .iter()
        .filter(|k| {
            k.library
                .as_deref()
                .zip(monitor)
                .is_some_and(|(l, m)| m.slug == l)
                || k.name_contains
                    .as_deref()
                    .is_some_and(|n| name.contains(&n.to_lowercase()))
        })
        .collect()
}

/// The library panel record for a monitor record.
pub fn panel_of(m: &MonitorFile) -> Option<&'static Panel> {
    m.panel_id.as_ref().and_then(|id| library().panels.get(id))
}

// ui/en.toml.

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

// flow.toml.

#[derive(Debug, Clone, Deserialize)]
pub struct StepDef {
    pub id: String,
    /// Goals that include this step; empty means all.
    #[serde(default)]
    pub goals: Vec<String>,
    /// Goals that leave this step out.
    #[serde(default)]
    pub skip_goals: Vec<String>,
    #[serde(default)]
    pub per_display: bool,
    /// Per-display steps that run for every connected screen, not only the ones chosen to calibrate.
    #[serde(default)]
    pub all_screens: bool,
    /// A named condition (see `flow::Flow`).
    pub when: Option<String>,
    /// Batch mode: a step that needs no colorimeter, done for every screen before the colorimeter is moved around.
    #[serde(default)]
    pub prepare: bool,
    /// Batch mode: a step left out (the "done" screen of each screen; the finish screen sums them all up).
    #[serde(default)]
    pub skip_in_batch: bool,
}

#[derive(Debug, Deserialize)]
struct FlowFile {
    step: Vec<StepDef>,
}

pub fn flow_steps() -> Result<Vec<StepDef>> {
    Ok(read_toml::<FlowFile>(&paths::data_dir().join("flow.toml"))?.step)
}

// pipeline.toml.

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

// reference-kinds.toml.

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
    find_ccss(&panels.get(tech)?.ccss)
}

/// A patch set shipped in `data/patches/`.
pub fn patches(name: &str) -> PathBuf {
    paths::data_dir()
        .join("patches")
        .join(format!("{name}.ti1"))
}
