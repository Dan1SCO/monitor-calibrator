//! The writers of the safe-change engine for a television: `TvWriter` (the TV's own settings, class `tv_api`) and
//! `KeyWriter` (remote keys, class `key_press`). They are the only code that asks the link to send a change. Which
//! settings exist, their limits and how each brand is asked are in `data/tv.toml`.

use super::{
    brands::{self, Vars},
    config::{Brand, Config, Setting},
    link::{Body, Intent, Link},
};
use crate::{
    changes::{Class, Refusal, Rules, SettingValue, Value, Writer},
    naming::{DisplayDirs, Naming},
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    rc::Rc,
};

pub type SharedLink = Rc<RefCell<Link>>;

/// What the TV is showing: writes land in this input and picture mode, so a backup records it and a put-back checks it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TvContext {
    pub input: String,
    pub mode: String,
    /// The input was really read from the TV. False when `input` is only the default a brand falls back to, which a
    /// write that names the input must never trust.
    #[serde(default)]
    pub input_read: bool,
}

impl TvContext {
    fn detail(&self) -> String {
        format!("input={};mode={}", self.input, self.mode)
    }
}

pub struct TvWriter {
    brand_id: String,
    brand: Brand,
    link: SharedLink,
    pub ctx: TvContext,
    /// Settings a read has found on this TV (an unverified setting is written only after this).
    seen: BTreeSet<String>,
    /// What this program last sent for a setting the TV cannot be asked about (the pattern generator, the app).
    shadow: BTreeMap<String, Value>,
    extra: BTreeMap<String, String>,
    /// Settings that could not be read, and why (for the backup).
    pub unreadable: Vec<(String, String)>,
    default_input: String,
}

impl TvWriter {
    pub fn new(brand_id: &str, cfg: &Config, link: SharedLink) -> Result<TvWriter> {
        let brand = cfg
            .brand
            .get(brand_id)
            .with_context(|| format!("no brand {brand_id}"))?
            .clone();
        let mut extra = BTreeMap::new();
        if let Some(a) = &brand.app {
            extra.insert("package".into(), a.package.clone());
            if let Some(x) = &a.activity {
                extra.insert("activity".into(), x.clone());
            }
            if let Some(x) = &a.apk {
                // The file on the stick: the guard's rule is that the path ends with the one named in tv.toml.
                extra.insert(
                    "apk".into(),
                    crate::paths::data_dir().join(x).display().to_string(),
                );
            }
        }
        Ok(TvWriter {
            brand_id: brand_id.to_string(),
            brand,
            link,
            ctx: TvContext::default(),
            seen: BTreeSet::new(),
            shadow: BTreeMap::new(),
            extra,
            unreadable: Vec::new(),
            default_input: cfg.session.default_input.clone(),
        })
    }

    /// The pattern window's place for the TV's own generator (pixels of its panel).
    pub fn set_window(&mut self, w: u32, h: u32, x: u32, y: u32) {
        for (k, v) in [("width", w), ("height", h), ("x", x), ("y", y)] {
            self.extra.insert(k.into(), v.to_string());
        }
    }

    pub fn brand_id(&self) -> &str {
        &self.brand_id
    }

    pub fn key_of(&self, id: &str) -> String {
        format!("{}:{id}", self.brand_id)
    }

    fn id_of<'a>(&self, key: &'a str) -> &'a str {
        key.split_once(':').map_or(key, |x| x.1)
    }

    fn setting(&self, key: &str) -> Result<&Setting> {
        let id = self.id_of(key);
        self.brand
            .setting(id)
            .with_context(|| format!("{id} is not a setting of this TV"))
    }

    fn vars(&self, s: &Setting, value: Option<&Value>) -> Vars {
        Vars {
            key: s.key.clone(),
            value: value.cloned(),
            input: self.ctx.input.clone(),
            mode: self.ctx.mode.clone(),
            extra: self.extra.clone(),
        }
    }

    /// Ask the TV what it shows (the input and the picture mode). A brand that cannot say gets the default input and
    /// the picture mode read as a setting.
    pub fn read_context(&mut self) {
        let mut ctx = TvContext {
            input: self.default_input.clone(),
            mode: String::new(),
            input_read: false,
        };
        for c in self.brand.context.clone() {
            let got = brands::build(&c.read, &Vars::default(), false)
                .and_then(|b| {
                    self.link
                        .borrow_mut()
                        .send(b, Intent::Context(c.id.clone()))
                })
                .and_then(|r| {
                    let j = c
                        .read
                        .pick
                        .as_deref()
                        .and_then(|p| brands::pick(&r, p))
                        .context("no answer in the reply")?;
                    let mut t = j.as_str().unwrap_or_default().to_string();
                    if let Some(p) = &c.read.strip_prefix {
                        t = t.strip_prefix(p.as_str()).unwrap_or(&t).to_string();
                    }
                    Ok(t)
                });
            match (c.id.as_str(), got) {
                ("input", Ok(t)) if !t.is_empty() => {
                    ctx.input = t;
                    ctx.input_read = true;
                }
                ("mode", Ok(t)) => ctx.mode = t,
                (id, Err(e)) => self
                    .unreadable
                    .push((format!("context {id}"), format!("{e:#}"))),
                _ => {}
            }
        }
        self.ctx = ctx;
    }

    /// The raw answers of the brand's information requests (model, software, inputs), for the backup.
    pub fn read_info(&mut self) -> BTreeMap<String, Json> {
        let mut out = BTreeMap::new();
        for i in self.brand.info.clone() {
            let r = brands::build(&i.call, &Vars::default(), false)
                .and_then(|b| self.link.borrow_mut().send(b, Intent::Info(i.id.clone())));
            out.insert(
                i.id.clone(),
                r.unwrap_or_else(|e| serde_json::json!({"error": format!("{e:#}")})),
            );
        }
        out
    }

    fn default_of(s: &Setting) -> Value {
        match s.kind.as_str() {
            "switch" => Value::Switch(s.shadow_on),
            "num" => brands::num_value(s, 0),
            _ => Value::None,
        }
    }
}

impl Writer for TvWriter {
    fn class(&self) -> Class {
        Class::TvApi
    }

    fn read(&mut self, key: &str) -> Result<(Value, Option<u32>)> {
        let s = self.setting(key)?.clone();
        let max =
            (s.kind == "num" && !brands::signed(&s)).then_some(s.max.unwrap_or(0).max(0) as u32);
        if s.shadow {
            return Ok((
                self.shadow
                    .get(&s.id)
                    .cloned()
                    .unwrap_or_else(|| TvWriter::default_of(&s)),
                max,
            ));
        }
        let call = self
            .brand
            .call_of(&s, false)
            .with_context(|| format!("{} cannot be read from this TV", s.label))?
            .clone();
        let body = brands::build(&call, &self.vars(&s, None), brands::signed(&s))?;
        let reply = self.link.borrow_mut().send(
            body,
            Intent::Read {
                key: key.to_string(),
            },
        )?;
        let j = call
            .pick
            .as_deref()
            .and_then(|p| brands::pick(&reply, p))
            .with_context(|| format!("the TV's answer has no {}", s.label))?;
        let v = brands::value_from(&s, j)?;
        self.seen.insert(s.id.clone());
        Ok((v, max))
    }

    fn check(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        let no = |t: String| Err(Refusal(t));
        let s = match self.setting(key) {
            Ok(s) => s,
            Err(e) => return no(format!("{e:#}")),
        };
        if !self.brand.writable(s) {
            return no(format!(
                "{} is read for the backup only, never changed from here",
                s.label
            ));
        }
        if s.unverified && !self.seen.contains(&s.id) {
            return no(format!(
                "{} has not been seen on this TV yet; the backup reads it first",
                s.label
            ));
        }
        match s.kind.as_str() {
            "num" => {
                let Some(n) = brands::as_i64(value) else {
                    return no(format!("{} takes a number", s.label));
                };
                let (lo, hi) = (s.min.unwrap_or(i64::MIN), s.max.unwrap_or(i64::MAX));
                if n < lo || n > hi {
                    return no(format!(
                        "{n} is outside what {} accepts ({lo} to {hi})",
                        s.label
                    ));
                }
            }
            "enum" => {
                let Value::Text(t) = value else {
                    return no(format!("{} takes one of its choices", s.label));
                };
                if !s.values.contains(t) {
                    return no(format!("{t} is not a choice of {}", s.label));
                }
            }
            "switch" => {
                if !matches!(value, Value::Switch(_)) {
                    return no(format!("{} is on or off", s.label));
                }
            }
            _ => return no(format!("{} cannot be set", s.label)),
        }
        // A write that names the picture mode and input needs both: a guess could land in another mode.
        let scoped = self
            .brand
            .call_of(s, true)
            .is_some_and(|c| c.params.as_deref().is_some_and(|p| p.contains("<mode>")));
        if scoped && (self.ctx.mode.is_empty() || self.ctx.input.is_empty() || !self.ctx.input_read)
        {
            return no("the TV did not say which picture mode and input it shows, so a change could land in the wrong one".into());
        }
        Ok(())
    }

    fn write(&mut self, key: &str, value: &Value) -> Result<Option<String>> {
        let s = self.setting(key)?.clone();
        let call = self
            .brand
            .call_of(&s, true)
            .with_context(|| format!("{} cannot be changed", s.label))?
            .clone();
        let vars = self.vars(&s, Some(value));
        if call.call == "adb" {
            let on = matches!(value, Value::Switch(true));
            for args in brands::adb_steps(&call, on, &vars) {
                self.link.borrow_mut().send(
                    Body::Adb { args },
                    Intent::Write {
                        key: key.to_string(),
                        value: value.clone(),
                    },
                )?;
            }
        } else {
            let body = brands::build(&call, &vars, brands::signed(&s))?;
            self.link.borrow_mut().send(
                body,
                Intent::Write {
                    key: key.to_string(),
                    value: value.clone(),
                },
            )?;
        }
        if s.shadow {
            self.shadow.insert(s.id.clone(), value.clone());
        }
        Ok(Some(self.ctx.detail()))
    }

    fn preview(&mut self, key: &str, value: &Value, detail: Option<&str>) -> Result<()> {
        // A look at one side of a change is still a write: it keeps the input and picture-mode guard of a put-back.
        self.restore(key, value, detail)
    }

    fn restore(&mut self, key: &str, before: &Value, detail: Option<&str>) -> Result<()> {
        if *before == Value::None {
            bail!("there is nothing recorded to put back");
        }
        // A tool switch the TV cannot be asked about has only the made-up "off" or 0 as its "before": it is never put
        // back as a number.
        if let Ok(s) = self.setting(key)
            && s.shadow
            && s.kind == "num"
        {
            bail!(
                "{} cannot be read from the TV, so the value before is not known and is not put back",
                s.label
            );
        }
        // LG writes name the picture mode and input in the setting's own group, so a put-back reaches the same one. Sony
        // and Samsung write to whatever the TV shows now: the put-back must find it showing what it showed then.
        if self.brand_id != "lg"
            && let Some(d) = detail
        {
            let before_ctx = self.ctx.detail();
            self.read_context();
            if self.ctx.detail() != d {
                let now = self.ctx.detail();
                self.ctx = TvContext::default();
                bail!(
                    "the TV shows {now} now, not {d} as when it was changed; put it back after switching it back (it showed {before_ctx} before this check)"
                );
            }
        }
        self.write(key, before).map(|_| ())
    }

    fn verify(
        &mut self,
        key: &str,
        wanted: &Value,
        _detail: Option<&str>,
    ) -> Result<Option<String>> {
        let s = self.setting(key)?.clone();
        if s.shadow {
            return Ok(Some(
                "not readable from the TV: check the picture with the colorimeter".into(),
            ));
        }
        // A real TV applies some changes a moment after it takes them (LG's settings route never answers at all), so the
        // read-back waits and tries again a few times before it calls a change not kept. The model TV answers at once.
        let live = self.link.borrow().is_live();
        let (delay, tries) = if live {
            (
                self.brand.read_back_delay_ms,
                self.brand.read_back_tries.max(1),
            )
        } else {
            (0, 1)
        };
        let mut last = Value::None;
        for _ in 0..tries {
            if delay > 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            let (got, _) = self.read(key)?;
            if self.same(key, wanted, &got) {
                return Ok(None);
            }
            last = got;
        }
        bail!(
            "the TV shows {} instead of {}",
            brands::text_of(&last),
            brands::text_of(wanted)
        )
    }

    fn snapshot(&mut self, _rules: &Rules) -> Vec<SettingValue> {
        self.unreadable.retain(|(k, _)| k.starts_with("context"));
        let mut out = Vec::new();
        for s in self.brand.setting.clone() {
            if s.shadow || self.brand.call_of(&s, false).is_none() {
                continue;
            }
            let key = self.key_of(&s.id);
            match self.read(&key) {
                Ok((value, max)) => out.push(SettingValue {
                    class: Class::TvApi,
                    key,
                    label: s.label.clone(),
                    value,
                    max,
                }),
                Err(e) => self.unreadable.push((s.id.clone(), format!("{e:#}"))),
            }
        }
        out
    }
}

/// Remote keys (the few of `[keys] allowed`). A key press has no value to read and nothing to put back.
pub struct KeyWriter {
    link: SharedLink,
    allowed: Vec<String>,
}

impl KeyWriter {
    pub fn new(cfg: &Config, link: SharedLink) -> KeyWriter {
        KeyWriter {
            link,
            allowed: cfg.keys.allowed.clone(),
        }
    }
}

impl Writer for KeyWriter {
    fn class(&self) -> Class {
        Class::KeyPress
    }

    fn read(&mut self, _key: &str) -> Result<(Value, Option<u32>)> {
        Ok((Value::None, None))
    }

    fn check(&self, key: &str, _value: &Value) -> Result<(), Refusal> {
        let name = key.strip_prefix("key:").unwrap_or(key);
        if self.allowed.iter().any(|k| k == name) {
            Ok(())
        } else {
            Err(Refusal(format!(
                "{name} is not a key this program may press"
            )))
        }
    }

    fn write(&mut self, key: &str, _value: &Value) -> Result<Option<String>> {
        let name = key.strip_prefix("key:").unwrap_or(key).to_string();
        self.link
            .borrow_mut()
            .send(Body::Key { name }, Intent::Other)?;
        Ok(None)
    }

    fn restore(&mut self, _key: &str, _before: &Value, _detail: Option<&str>) -> Result<()> {
        Ok(())
    }

    fn verify(
        &mut self,
        _key: &str,
        _wanted: &Value,
        _detail: Option<&str>,
    ) -> Result<Option<String>> {
        Ok(Some(
            "a key press is checked by what the TV then shows".into(),
        ))
    }

    fn snapshot(&mut self, _rules: &Rules) -> Vec<SettingValue> {
        Vec::new()
    }
}

// ---- the backup file -----------------------------------------------------------------------------------------------

/// Everything read from a TV before a change: the raw answers as they came, the parsed settings, what the TV showed,
/// and what could not be read or is set by the person. Saved beside the engine's own snapshot and parsed again to prove it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TvBackup {
    pub created: String,
    pub brand: String,
    pub model: String,
    pub context: TvContext,
    pub info: BTreeMap<String, Json>,
    pub settings: Vec<SettingValue>,
    pub unreadable: Vec<(String, String)>,
    /// Settings with no setter on this brand: their labels, set by the person.
    pub set_by_person: Vec<String>,
}

impl TvBackup {
    pub fn take(w: &mut TvWriter, model: &str, rules: &Rules) -> TvBackup {
        w.unreadable.clear();
        w.read_context();
        let info = w.read_info();
        let settings = w.snapshot(rules);
        TvBackup {
            created: crate::changes::now_text(),
            brand: w.brand_id.clone(),
            model: model.to_string(),
            context: w.ctx.clone(),
            info,
            settings,
            unreadable: w.unreadable.clone(),
            set_by_person: w.brand.guided.iter().map(|g| g.label.clone()).collect(),
        }
    }

    /// Save as `<date time> before TV details.json` in the screen's Backups folder.
    pub fn save(&self, dirs: &DisplayDirs, naming: &Naming) -> Result<PathBuf> {
        let dir = dirs.backups();
        fs::create_dir_all(&dir)?;
        let base = naming.backup_file(chrono::Local::now().naive_local(), "TV details");
        let stem = base.trim_end_matches(".json");
        let name = naming.unique_file(&[&dir], stem, "json");
        let path = dir.join(name);
        fs::write(&path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("cannot save {}", path.display()))?;
        Ok(path)
    }

    /// Read the file back and check it holds what was taken.
    pub fn verify_file(&self, path: &std::path::Path) -> Result<()> {
        let back: TvBackup = serde_json::from_str(&fs::read_to_string(path)?)
            .with_context(|| format!("{} does not read back", path.display()))?;
        if back.settings.len() != self.settings.len()
            || back
                .settings
                .iter()
                .zip(&self.settings)
                .any(|(a, b)| a.key != b.key || a.value != b.value)
        {
            bail!("the saved backup does not match what was read");
        }
        Ok(())
    }
}
