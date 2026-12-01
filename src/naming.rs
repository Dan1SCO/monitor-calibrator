//! Names people see: a screen's friendly name, the title and file name of its colour profile, and the backup and report
//! file names. All the patterns are in `data/naming.toml`; nothing here shows an id or a hash. Names use only
//! characters that Windows and macOS both accept as file names.

use crate::{display::Display, paths};
use anyhow::Result;
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Deserialize)]
struct NamingFile {
    separator: String,
    ascii_separator: String,
    backup_name: String,
    report_name: String,
    forbidden_chars: String,
    reserved_names: Vec<String>,
    max_name_len: usize,
    #[serde(default)]
    friendly: BTreeMap<String, String>,
    /// A television's long library name is cut at the first of these (the model codes in brackets, "A / B" lists).
    #[serde(default)]
    tv_cut_at: Vec<String>,
    /// Serial numbers that many monitors share (a factory placeholder, all zeros, none). A screen with one of them
    /// is told apart from an identical one by its connection.
    #[serde(default)]
    placeholder_serials: Vec<String>,
}

/// The naming rules (`data/naming.toml`) and the month names (`months_short` in `data/ui/en.toml`).
#[derive(Debug, Clone)]
pub struct Naming {
    f: NamingFile,
    months: Vec<String>,
}

impl Naming {
    /// Read the rules. A missing or damaged file gives the built-in defaults, so a damaged stick still names things.
    pub fn load() -> Naming {
        let f = fs::read_to_string(paths::data_dir().join("naming.toml"))
            .ok()
            .and_then(|t| toml::from_str::<NamingFile>(&t).ok())
            .unwrap_or_else(|| NamingFile {
                separator: " \u{B7} ".into(),
                ascii_separator: " - ".into(),
                backup_name: "{date} {time} before {action}".into(),
                report_name: "{date} {target}".into(),
                forbidden_chars: "<>:\"/\\|?*".into(),
                reserved_names: Vec::new(),
                max_name_len: 60,
                friendly: BTreeMap::new(),
                tv_cut_at: vec![" (".into(), " / ".into()],
                placeholder_serials: vec!["01010101".into(), "00000000".into()],
            });
        let months = fs::read_to_string(paths::data_dir().join("ui").join("en.toml"))
            .ok()
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|t| t.get("months_short")?.as_str().map(str::to_string))
            .map(|s| s.split_whitespace().map(str::to_string).collect::<Vec<_>>())
            .filter(|m| m.len() == 12)
            .unwrap_or_else(|| {
                "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec"
                    .split(' ')
                    .map(str::to_string)
                    .collect()
            });
        Naming { f, months }
    }

    /// What a screen is kept under (its name, its history): its monitor id, and when the serial in that id is a
    /// placeholder that identical monitors share, the connection as well, so two of them never share a key. Never
    /// shown to anyone.
    pub fn screen_key(&self, d: &Display) -> String {
        let id = d.monitor_id();
        let serial = id.rsplit('-').next().unwrap_or("");
        let placeholder = serial.is_empty()
            || serial.chars().all(|c| c == '0')
            || self
                .f
                .placeholder_serials
                .iter()
                .any(|p| p.eq_ignore_ascii_case(serial));
        if placeholder && !d.instance.is_empty() {
            format!("{id}@{}", d.instance)
        } else {
            id
        }
    }

    /// The screen with this key in a fresh list, never found by display number. Identical monitors sharing a key are
    /// told apart by `instance`; with no way to tell, none rather than a guess.
    pub fn find<'a>(&self, list: &'a [Display], key: &str, instance: &str) -> Option<&'a Display> {
        let same: Vec<&Display> = list.iter().filter(|d| self.screen_key(d) == key).collect();
        match same.as_slice() {
            [one] => Some(*one),
            _ => same.into_iter().find(|d| d.instance == instance),
        }
    }

    /// The library's friendly name for a model, else "<brand> <model>".
    pub fn friendly(&self, slug: &str, brand: &str, model: &str) -> String {
        self.f
            .friendly
            .get(slug)
            .cloned()
            .unwrap_or_else(|| format!("{brand} {model}").trim().to_string())
    }

    /// A television's name for folders and screens: the library's friendly name when it has one, else the brand and the
    /// model cut at the first of `tv_cut_at` ("LG OLED C4 / B4 (OLED42C4 to ...)" becomes "LG OLED C4").
    pub fn friendly_tv(&self, slug: &str, brand: &str, model: &str) -> String {
        if let Some(n) = self.f.friendly.get(slug) {
            return n.clone();
        }
        let cut = self
            .f
            .tv_cut_at
            .iter()
            .filter_map(|s| model.find(s.as_str()))
            .min()
            .unwrap_or(model.len());
        let short = model[..cut].trim();
        if short.to_lowercase().starts_with(&brand.to_lowercase()) {
            short.to_string()
        } else {
            format!("{brand} {short}").trim().to_string()
        }
    }

    /// One part of a name made safe for a file or folder name on Windows and macOS: no forbidden or control
    /// characters, no run of spaces, no trailing dot or space, not a name Windows reserves, not too long.
    pub fn safe(&self, s: &str) -> String {
        let cleaned: String = s
            .chars()
            .map(|c| {
                if c.is_control() || self.f.forbidden_chars.contains(c) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let mut out = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        if out.chars().count() > self.f.max_name_len {
            out = out.chars().take(self.f.max_name_len).collect();
        }
        let out = out.trim_matches(|c| c == ' ' || c == '.').to_string();
        let stem = out.split('.').next().unwrap_or_default().to_uppercase();
        if out.is_empty() {
            "Screen".to_string()
        } else if self.f.reserved_names.contains(&stem) {
            format!("{out} screen")
        } else {
            out
        }
    }

    fn sep(&self, ascii: bool) -> &str {
        if ascii {
            &self.f.ascii_separator
        } else {
            &self.f.separator
        }
    }

    /// "1 Dec 2026".
    pub fn long_date(&self, d: NaiveDate) -> String {
        format!(
            "{} {} {}",
            d.day(),
            self.months[d.month0() as usize],
            d.year()
        )
    }

    /// The profile's title, which the system shows: `<Name> · <Target> · <D Mon YYYY>`. `ascii` swaps the separator
    /// for the plain one, for the tools that take only ASCII on their command line.
    pub fn profile_title(&self, name: &str, target: &str, d: NaiveDate, ascii: bool) -> String {
        let s = self.sep(ascii);
        format!("{name}{s}{target}{s}{}", self.long_date(d))
    }

    /// The profile's file name without its extension: `<Name> · <Target> · <YYYY-MM-DD>`, every part made safe.
    pub fn profile_stem(&self, name: &str, target: &str, d: NaiveDate, ascii: bool) -> String {
        let s = self.sep(ascii);
        format!(
            "{}{s}{}{s}{}",
            self.safe(name),
            self.safe(target),
            d.format("%Y-%m-%d")
        )
    }

    /// `<stem>.<ext>`, or `<stem> 2.<ext>`, `<stem> 3.<ext>` when that name is already in any of `dirs`.
    pub fn unique_file(&self, dirs: &[&Path], stem: &str, ext: &str) -> String {
        let mut n = 1;
        loop {
            let name = if n == 1 {
                format!("{stem}.{ext}")
            } else {
                format!("{stem} {n}.{ext}")
            };
            if !dirs.iter().any(|d| d.join(&name).exists()) {
                return name;
            }
            n += 1;
        }
    }

    /// `<YYYY-MM-DD HH.MM> before <action>.json`.
    pub fn backup_file(&self, now: NaiveDateTime, action: &str) -> String {
        let n = self
            .f
            .backup_name
            .replace("{date}", &now.format("%Y-%m-%d").to_string())
            .replace("{time}", &now.format("%H.%M").to_string())
            .replace("{action}", &self.safe(action));
        format!("{n}.json")
    }

    /// `<YYYY-MM-DD> <Target>.html`.
    pub fn report_file(&self, d: NaiveDate, target: &str) -> String {
        let n = self
            .f
            .report_name
            .replace("{date}", &d.format("%Y-%m-%d").to_string())
            .replace("{target}", &self.safe(target));
        format!("{n}.html")
    }
}

// Screens: friendly name and folders.

/// The names of the screens, kept for good in `Displays/names.json`, one per screen key (see [`Naming::screen_key`]).
/// A name is stored the first time a screen is seen, so it never changes with the order the screens are listed in;
/// renaming replaces it.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct UserNames(BTreeMap<String, String>);

impl UserNames {
    fn file() -> PathBuf {
        paths::displays_dir().join("names.json")
    }

    pub fn load() -> UserNames {
        fs::read_to_string(Self::file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, d: &Display, naming: &Naming) -> Option<&String> {
        self.0.get(&naming.screen_key(d))
    }

    fn save(&self) -> Result<()> {
        fs::create_dir_all(paths::displays_dir())?;
        fs::write(Self::file(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Keep a new name for this screen. The name is made unique among the other screens' names.
    pub fn rename(&mut self, d: &Display, name: &str, naming: &Naming) -> Result<()> {
        let key = naming.screen_key(d);
        let base = naming.safe(name);
        let taken: Vec<String> = self
            .0
            .iter()
            .filter(|(k, _)| **k != key)
            .map(|(_, v)| v.to_lowercase())
            .collect();
        self.0.insert(key, free_name(&base, &taken));
        self.save()
    }
}

/// `base`, or `base 2`, `base 3` ... when the name is taken (compared without regard to case).
fn free_name(base: &str, taken: &[String]) -> String {
    let mut n = 1u32;
    loop {
        let cand = if n == 1 {
            base.to_string()
        } else {
            format!("{base} {n}")
        };
        if !taken.contains(&cand.to_lowercase()) {
            return cand;
        }
        n += 1;
    }
}

/// The names of all screens at once: the one already kept for the screen, else the library's name, else the system's
/// own name. A new name is made different from every name already kept and from the others in this list ("MSI X50",
/// then "MSI X50 2"), and kept, so it is the same next time whatever order the screens come in. Two identical
/// monitors have the same id, so the connection is part of their key (`Naming::screen_key`). `save` is false for a
/// run that must write nothing (a screenshot run).
pub fn assign_names(
    displays: &[Display],
    library_names: &[Option<String>],
    names: &mut UserNames,
    naming: &Naming,
    save: bool,
) -> Vec<String> {
    // Names kept before keys carried the connection are used for a monitor id that exactly one screen has.
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for (i, d) in displays.iter().enumerate() {
        let key = naming.screen_key(d);
        if let Some(n) = names.0.get(&key) {
            out.push(n.clone());
            continue;
        }
        let id = d.monitor_id();
        let same_id = displays.iter().filter(|x| x.monitor_id() == id).count();
        let legacy = (same_id == 1 && key != id)
            .then(|| names.0.get(&id).cloned())
            .flatten();
        let base = legacy.unwrap_or_else(|| {
            library_names
                .get(i)
                .cloned()
                .flatten()
                .filter(|n| !n.trim().is_empty())
                .map(|n| naming.safe(&n))
                .unwrap_or_else(|| {
                    if d.name.trim().is_empty() {
                        "Screen".to_string()
                    } else {
                        naming.safe(d.name.trim())
                    }
                })
        });
        let taken: Vec<String> = names
            .0
            .values()
            .chain(out.iter())
            .map(|v| v.to_lowercase())
            .collect();
        let name = free_name(&base, &taken);
        names.0.insert(key, name.clone());
        changed = true;
        out.push(name);
    }
    if changed && save {
        // A name that cannot be kept is still used for this run; the next run works it out the same way.
        let _ = names.save();
    }
    out
}

/// A screen's folders on the stick: `Displays/<Name>/{Profiles,Backups,Reports}`.
#[derive(Debug, Clone)]
pub struct DisplayDirs {
    pub root: PathBuf,
}

impl DisplayDirs {
    pub fn new(naming: &Naming, friendly: &str) -> DisplayDirs {
        DisplayDirs {
            root: paths::displays_dir().join(naming.safe(friendly)),
        }
    }

    pub fn profiles(&self) -> PathBuf {
        self.root.join("Profiles")
    }

    pub fn backups(&self) -> PathBuf {
        self.root.join("Backups")
    }

    pub fn reports(&self) -> PathBuf {
        self.root.join("Reports")
    }

    /// Working files of a measuring run (readings, curves, the run log), one folder per start, named by date and time.
    pub fn work(&self) -> PathBuf {
        self.root.join("Work")
    }

    pub fn create(&self) -> Result<()> {
        for d in [self.profiles(), self.backups(), self.reports(), self.work()] {
            fs::create_dir_all(d)?;
        }
        Ok(())
    }
}

/// The names of the screens for a command-line command: the same names the window gives them (`assign_names`), so
/// both write into the same `Displays/<Name>` folders. `save` is true for a command that changes something.
pub fn cli_names(
    displays: &[Display],
    monitors: &[crate::data::MonitorFile],
    save: bool,
) -> Vec<String> {
    let lib: Vec<Option<String>> = displays
        .iter()
        .map(|d| crate::data::monitor_for(monitors, d).map(|m| m.name.clone()))
        .collect();
    assign_names(
        displays,
        &lib,
        &mut UserNames::load(),
        &Naming::load(),
        save,
    )
}
