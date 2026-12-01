//! The one path every device change takes: snapshot, plan against the class allow-list and the device's own limits, one
//! card confirmed once, apply one change at a time (log row first, write, read back), then the monitor's save
//! (`Applier::finish`). A mismatch stops and offers a put-back. A loop that adjusts by measuring is one card row
//! and one log row.

use crate::{
    data::Texts,
    ddc::{self, DENIED_WRITES},
    naming::{DisplayDirs, Naming},
    paths,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

// Kinds of device and values.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    MonitorDdc,
    OsProfile,
    OsLoader,
    OsRefresh,
    TvApi,
    KeyPress,
}

/// Who holds a setting once it is made: the monitor itself (its own memory), or this computer (the operating system).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keeper {
    /// Older logs and devices the kit does not classify (a television).
    #[default]
    Unknown,
    Monitor,
    Computer,
}

/// Writer key for "Save Current Settings" (MCCS 0x0C, not the setting numbered 0x0C): never on a card, nothing to put back.
pub const DDC_SAVE_KEY: &str = "ddc_save";

impl Class {
    /// Who keeps what this class changes.
    pub fn keeper(self) -> Keeper {
        match self {
            Class::MonitorDdc => Keeper::Monitor,
            Class::OsProfile | Class::OsLoader | Class::OsRefresh => Keeper::Computer,
            Class::TvApi | Class::KeyPress => Keeper::Unknown,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Class::MonitorDdc => "monitor_ddc",
            Class::OsProfile => "os_profile",
            Class::OsLoader => "os_loader",
            Class::OsRefresh => "os_refresh",
            Class::TvApi => "tv_api",
            Class::KeyPress => "key_press",
        }
    }
}

/// What a setting holds. `None` is "nothing set" (for example a display with no profile of its own).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "v", rename_all = "snake_case")]
pub enum Value {
    Num(u32),
    Text(String),
    Switch(bool),
    None,
}

impl Value {
    /// Plain words for the card. A text that is a file path shows only the file's name.
    pub fn show(&self, t: &Texts) -> String {
        match self {
            Value::Num(n) => n.to_string(),
            // A file path shows only the file's name; any other text ("BT.1886", "2.2", "-5") shows as it is.
            Value::Text(s) if s.contains('/') || s.contains('\\') => Path::new(s)
                .file_stem()
                .map_or_else(|| s.clone(), |n| n.to_string_lossy().into_owned()),
            Value::Text(s) => s.clone(),
            Value::Switch(true) => t.get("value_on"),
            Value::Switch(false) => t.get("value_off"),
            Value::None => t.get("value_none"),
        }
    }
}

/// A change the engine will not make, in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refusal {}

impl From<ddc::PolicyError> for Refusal {
    fn from(e: ddc::PolicyError) -> Self {
        Refusal(e.to_string())
    }
}

// Rules (data/safe-change.toml).

#[derive(Debug, Clone, Default, Deserialize)]
struct ClassRules {
    #[serde(default)]
    title_key: String,
    #[serde(default)]
    allow: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct HardDeny {
    #[serde(default)]
    ddc: Vec<String>,
    ddc_from: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UndoRules {
    pub confirm_hold_ms: u32,
    pub recent_count: usize,
}

impl Default for UndoRules {
    fn default() -> Self {
        UndoRules {
            confirm_hold_ms: 1200,
            recent_count: 12,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct RulesFile {
    #[serde(default)]
    class: BTreeMap<String, ClassRules>,
    #[serde(default)]
    hard_deny: HardDeny,
    #[serde(default)]
    undo: UndoRules,
    #[serde(default)]
    ddc_labels: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
pub struct Rules {
    f: RulesFile,
}

fn hex_code(s: &str) -> Option<u8> {
    u8::from_str_radix(
        s.trim().trim_start_matches("0x").trim_start_matches("0X"),
        16,
    )
    .ok()
}

impl Rules {
    /// Read the rules. A missing or damaged file leaves the allow-lists empty, so nothing is allowed: the safe way
    /// to fail. The never-write monitor codes are fixed in the program either way.
    pub fn load() -> Rules {
        let f = fs::read_to_string(paths::data_dir().join("safe-change.toml"))
            .ok()
            .and_then(|t| toml::from_str::<RulesFile>(&t).ok())
            .unwrap_or_default();
        Rules { f }
    }

    pub fn undo(&self) -> &UndoRules {
        &self.f.undo
    }

    /// The text key for the title of a kind of change.
    pub fn title_key(&self, c: Class) -> String {
        self.f
            .class
            .get(c.key())
            .map(|r| r.title_key.clone())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| "changes_kind_other".to_string())
    }

    /// Plain words for a monitor code.
    pub fn ddc_label(&self, code: u8) -> String {
        self.f
            .ddc_labels
            .get(&format!("0x{code:02X}"))
            .cloned()
            // Codes 0xE0-0xFF are each maker's own; anything else unnamed is still not shown as a number.
            .unwrap_or_else(|| {
                if code >= 0xE0 {
                    "A maker's hidden setting".to_string()
                } else {
                    "A monitor setting".to_string()
                }
            })
    }

    /// Whether a key of a class may be changed at all.
    pub fn check(&self, class: Class, key: &str) -> Result<(), Refusal> {
        // A TV key names its brand ("lg:picture.backlight"); an entry ending in * allows everything under that start.
        let listed = self.f.class.get(class.key()).is_some_and(|c| {
            c.allow
                .iter()
                .any(|a| a == key || a.strip_suffix('*').is_some_and(|p| key.starts_with(p)))
        });
        if !listed {
            return Err(Refusal(format!(
                "{key} is not on the allow-list for this kind of device"
            )));
        }
        if matches!(class, Class::TvApi | Class::KeyPress) {
            // The never-send words of the brand are checked here as well as at the link.
            let brand = key.split(':').next().unwrap_or("");
            let k = key.to_lowercase();
            if let Some(t) = crate::tv::link::fixed_deny(brand)
                .iter()
                .find(|t| k.contains(**t))
            {
                return Err(Refusal(format!(
                    "{key} names {t}, which is never changed on a television"
                )));
            }
        }
        if class == Class::MonitorDdc && key == DDC_SAVE_KEY {
            // The save command is on the allow-list (checked above); it names no setting code.
            return Ok(());
        }
        if class == Class::MonitorDdc {
            let code = key
                .strip_prefix("ddc:")
                .and_then(hex_code)
                .ok_or_else(|| Refusal(format!("{key} is not a monitor setting")))?;
            let from = self
                .f
                .hard_deny
                .ddc_from
                .as_deref()
                .and_then(hex_code)
                .unwrap_or(0xE0)
                .min(0xE0);
            let denied = DENIED_WRITES.contains(&code)
                || self
                    .f
                    .hard_deny
                    .ddc
                    .iter()
                    .filter_map(|c| hex_code(c))
                    .any(|c| c == code);
            if denied || code >= from {
                // Plain words for the card; the code number stays in the log only.
                return Err(Refusal(
                    "The kit never changes this, to keep the screen safe".into(),
                ));
            }
            if !ddc::ALLOWED_WRITES.contains(&code) {
                return Err(Refusal(
                    "The kit only changes the standard settings every monitor shares".into(),
                ));
            }
        }
        Ok(())
    }
}

// Writers.

/// One setting read for a snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingValue {
    pub class: Class,
    pub key: String,
    pub label: String,
    pub value: Value,
    pub max: Option<u32>,
    /// Who keeps this setting: the monitor or this computer (older snapshots say nothing).
    #[serde(default)]
    pub kept_by: Keeper,
}

/// What can read and change one kind of device. The only place a device is written.
pub trait Writer {
    fn class(&self) -> Class;
    /// The current value of a setting, and its largest value when it has a range.
    fn read(&mut self, key: &str) -> Result<(Value, Option<u32>)>;
    /// The device's own rules for this change, beyond the allow-list (a monitor's capability list, a name taken).
    fn check(&self, key: &str, value: &Value) -> Result<(), Refusal>;
    /// Make the change. May return a detail the log keeps for putting it back (for example the installed file).
    fn write(&mut self, key: &str, value: &Value) -> Result<Option<String>>;
    /// Put a setting back to what it was.
    fn restore(&mut self, key: &str, before: &Value, _detail: Option<&str>) -> Result<()> {
        self.write(key, before).map(|_| ())
    }
    /// The device's rules for a temporary look at a value that was already changed once (the before/after preview).
    /// A profile that is already installed is fine to show; everything else follows `check`.
    fn check_preview(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        self.check(key, value)
    }
    /// Show one side of an applied change on the device without putting anything for good. `detail` is what the
    /// change recorded (for a TV, the input and picture mode it landed in).
    fn preview(&mut self, key: &str, value: &Value, _detail: Option<&str>) -> Result<()> {
        self.restore(key, value, None)
    }
    /// The value to record as "after" once the change is made (a profile: the installed copy, not the source file).
    fn settled(&self, wanted: &Value, _detail: Option<&str>) -> Value {
        wanted.clone()
    }
    /// Whether two values count as the same setting.
    fn same(&self, _key: &str, a: &Value, b: &Value) -> bool {
        a == b
    }
    /// Read back after a write. Err names the mismatch; Ok may carry a note for the log.
    fn verify(
        &mut self,
        key: &str,
        wanted: &Value,
        _detail: Option<&str>,
    ) -> Result<Option<String>> {
        let (got, _) = self.read(key)?;
        if self.same(key, wanted, &got) {
            Ok(None)
        } else {
            bail!("read back {got:?} instead of {wanted:?}")
        }
    }
    /// Every readable setting, for a snapshot.
    fn snapshot(&mut self, rules: &Rules) -> Vec<SettingValue>;
}

/// The writers for one display and its computer.
#[derive(Default)]
pub struct WriterSet {
    writers: Vec<Box<dyn Writer>>,
}

impl WriterSet {
    pub fn new() -> WriterSet {
        WriterSet::default()
    }

    pub fn with(mut self, w: impl Writer + 'static) -> WriterSet {
        self.writers.push(Box::new(w));
        self
    }

    pub fn get(&mut self, c: Class) -> Option<&mut (dyn Writer + 'static)> {
        self.writers
            .iter_mut()
            .find(|w| w.class() == c)
            .map(|w| &mut **w)
    }

    fn get_ref(&self, c: Class) -> Option<&(dyn Writer + 'static)> {
        self.writers.iter().find(|w| w.class() == c).map(|w| &**w)
    }
}

// Snapshot.

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Internal key (the screen's EDID id and connection), never shown.
    pub key: String,
    /// The friendly name people see.
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub created: String,
    pub action: String,
    pub device: Device,
    pub settings: Vec<SettingValue>,
}

pub fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

impl Snapshot {
    /// Read every readable setting from every writer.
    pub fn take(rules: &Rules, action: &str, device: &Device, set: &mut WriterSet) -> Snapshot {
        let settings = set
            .writers
            .iter_mut()
            .flat_map(|w| w.snapshot(rules))
            .collect();
        Snapshot {
            created: now_text(),
            action: action.to_string(),
            device: device.clone(),
            settings,
        }
    }

    /// Save as `<YYYY-MM-DD HH.MM> before <action>.json` in the screen's Backups folder. Nothing is overwritten.
    pub fn save(&self, dirs: &DisplayDirs, naming: &Naming) -> Result<PathBuf> {
        let dir = dirs.backups();
        fs::create_dir_all(&dir)?;
        let base = naming.backup_file(chrono::Local::now().naive_local(), &self.action);
        let stem = base.trim_end_matches(".json");
        let name = naming.unique_file(&[&dir], stem, "json");
        let path = dir.join(name);
        fs::write(&path, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("cannot save {}", path.display()))?;
        Ok(path)
    }
}

// The log.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Written to the log, the device may or may not have changed yet. A session that ends here is offered undo.
    Pending,
    Applied,
    /// The device did not keep it.
    Failed,
    /// Put back. The row stays, struck through, with "Redo".
    Reverted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub session: String,
    pub action: String,
    pub at: String,
    pub class: Class,
    pub device_key: String,
    pub device_name: String,
    pub key: String,
    pub label: String,
    pub before: Value,
    pub after: Value,
    pub max: Option<u32>,
    /// Linked changes (the same group) are put back together.
    pub group: Option<String>,
    pub status: Status,
    /// Made for the length of a job and switched back by it (the loader pause).
    pub temporary: bool,
    /// A before/after look at an earlier change; never listed among the changes to undo.
    pub preview: bool,
    pub adjust: Option<(u32, u32)>,
    pub detail: Option<String>,
    pub note: Option<String>,
    pub reverted_at: Option<String>,
    /// What was asked for, before the writer settled `after` (a profile: the stick file, whose installed copy a
    /// put-back removes). "Redo" starts from it. Older logs have none.
    #[serde(default)]
    pub source: Option<Value>,
    /// Who keeps what this row changed: the monitor or this computer.
    #[serde(default)]
    pub kept_by: Keeper,
    /// A device action with nothing to put back (the monitor's save command): in the log, never listed to undo.
    #[serde(default)]
    pub action_only: bool,
}

impl Entry {
    /// The value "Redo" asks the device for again.
    pub fn redo_value(&self) -> Value {
        self.source.clone().unwrap_or_else(|| self.after.clone())
    }
}

/// The visit a log session belongs to. A fix made during a visit has its own session (so finishing it does not
/// finish the whole visit), written `<visit> fix <n>`.
pub fn visit_of(session: &str) -> &str {
    session.split_once(" fix ").map_or(session, |(v, _)| v)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionRec {
    pub id: String,
    pub started: String,
    /// The visit finished (the profile is installed and checked): quitting now is not a crash.
    pub complete: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LogFile {
    next_id: u64,
    sessions: Vec<SessionRec>,
    entries: Vec<Entry>,
    /// The row whose "before" is being shown as a preview right now. A visit that ends here must put its "after" back.
    #[serde(default)]
    previewing: Option<u64>,
}

/// Which side of a change the before/after preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

/// The change log of one screen. Each change re-saves the file at once, so a crash loses nothing.
pub struct ChangeLog {
    path: PathBuf,
    f: LogFile,
    /// Set when the file on disk could not be read and could not be copied aside either: saving would overwrite the
    /// only record of the "before" values, so every save is refused and says why.
    blocked: Option<String>,
}

/// File name of the log inside a screen's Backups folder.
pub const LOG_FILE: &str = "change log.json";

/// Copy a damaged log to `change log (damaged, <date time>).json` (a number is added when that is taken).
fn copy_aside(path: &Path) -> Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let mut n = 1u32;
    loop {
        let name = if n == 1 {
            format!("change log (damaged, {stamp}).json")
        } else {
            format!("change log (damaged, {stamp}) {n}.json")
        };
        let to = dir.join(name);
        if !to.exists() {
            fs::copy(path, &to).with_context(|| format!("cannot write {}", to.display()))?;
            return Ok(to);
        }
        n += 1;
    }
}

impl ChangeLog {
    /// Open (or start) the log at `path`. A file that cannot be read is first copied aside, never discarded.
    pub fn open(path: &Path) -> ChangeLog {
        let mut blocked = None;
        let f = match fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
                // Each damaged copy has a name of its own, so an earlier one is never written over. If no copy can be
                // made, nothing is saved at all: the damaged file stays the only record.
                if let Err(why) = copy_aside(path) {
                    blocked = Some(format!(
                        "the change log {} is damaged ({e}) and could not be copied aside ({why:#}), so nothing is changed",
                        path.display()
                    ));
                }
                LogFile::default()
            }),
            Err(e) if path.exists() => {
                blocked = Some(format!(
                    "the change log {} cannot be read ({e}), so nothing is changed",
                    path.display()
                ));
                LogFile::default()
            }
            Err(_) => LogFile::default(),
        };
        ChangeLog {
            path: path.to_path_buf(),
            f,
            blocked,
        }
    }

    /// Read a log without ever writing anything: None when it is missing or damaged (a damaged one is not copied
    /// aside here, which `open` would do). For the looks that only read ("since last time", the power test).
    pub fn peek(path: &Path) -> Option<ChangeLog> {
        let f = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
        Some(ChangeLog {
            path: path.to_path_buf(),
            f,
            blocked: Some("opened only to look at".to_string()),
        })
    }

    /// Why this log cannot be saved, when it cannot.
    pub fn blocked(&self) -> Option<&str> {
        self.blocked.as_deref()
    }

    pub fn for_display(dirs: &DisplayDirs) -> ChangeLog {
        ChangeLog::open(&dirs.backups().join(LOG_FILE))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn entries(&self) -> &[Entry] {
        &self.f.entries
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.f.entries.iter().find(|e| e.id == id)
    }

    pub fn sessions(&self) -> &[SessionRec] {
        &self.f.sessions
    }

    /// The row left showing its "before" by a preview that was never switched back.
    pub fn previewing(&self) -> Option<u64> {
        self.f.previewing
    }

    /// Write the log: a temporary file first, then moved over the old one, so a crash never leaves half a file.
    pub fn save(&self) -> Result<()> {
        if let Some(why) = &self.blocked {
            bail!("{why}");
        }
        if let Some(d) = self.path.parent() {
            fs::create_dir_all(d)?;
        }
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&self.f)?)?;
        fs::rename(&tmp, &self.path).with_context(|| format!("cannot save {}", self.path.display()))
    }

    pub fn begin_session(&mut self, id: &str) -> Result<()> {
        if !self.f.sessions.iter().any(|s| s.id == id) {
            self.f.sessions.push(SessionRec {
                id: id.to_string(),
                started: now_text(),
                complete: false,
            });
            self.save()?;
        }
        Ok(())
    }

    pub fn complete_session(&mut self, id: &str) -> Result<()> {
        for s in self.f.sessions.iter_mut().filter(|s| s.id == id) {
            s.complete = true;
        }
        self.save()
    }

    fn session_complete(&self, id: &str) -> bool {
        self.f.sessions.iter().any(|s| s.id == id && s.complete)
    }

    fn add(&mut self, mut e: Entry) -> Result<u64> {
        // A new change after a visit was completed makes that visit open again (the monitor's save is no change).
        if !e.temporary && !e.action_only {
            for s in self.f.sessions.iter_mut().filter(|s| s.id == e.session) {
                s.complete = false;
            }
        }
        self.f.next_id += 1;
        e.id = self.f.next_id;
        let id = e.id;
        self.f.entries.push(e);
        self.save()?;
        Ok(id)
    }

    fn update(&mut self, id: u64, f: impl FnOnce(&mut Entry)) -> Result<()> {
        if let Some(e) = self.f.entries.iter_mut().find(|e| e.id == id) {
            f(e);
        }
        self.save()
    }

    /// Entries a start-up check should offer to put back: changes that were started and never finished, and
    /// changes of a visit that was never completed. A completed visit is final, except a temporary change (the
    /// loader pause) that was never switched back.
    pub fn unfinished(&self) -> Vec<&Entry> {
        self.f
            .entries
            .iter()
            .filter(|e| !e.preview && !e.action_only)
            .filter(|e| match e.status {
                Status::Pending => true,
                Status::Applied => e.temporary || !self.session_complete(&e.session),
                Status::Failed | Status::Reverted => false,
            })
            .collect()
    }

    /// Record a change that is already made and will be switched back by the caller (a temporary change).
    #[allow(clippy::too_many_arguments)]
    pub fn record_temporary(
        &mut self,
        session: &str,
        action: &str,
        device: &Device,
        class: Class,
        key: &str,
        label: &str,
        before: Value,
        after: Value,
    ) -> Result<u64> {
        self.add(Entry {
            id: 0,
            session: session.to_string(),
            action: action.to_string(),
            at: now_text(),
            class,
            device_key: device.key.clone(),
            device_name: device.name.clone(),
            key: key.to_string(),
            label: label.to_string(),
            before,
            after,
            max: None,
            group: None,
            status: Status::Applied,
            temporary: true,
            preview: false,
            adjust: None,
            detail: None,
            note: None,
            reverted_at: None,
            source: None,
            kept_by: class.keeper(),
            action_only: false,
        })
    }

    pub fn mark_reverted(&mut self, id: u64) -> Result<()> {
        self.update(id, |e| {
            e.status = Status::Reverted;
            e.reverted_at = Some(now_text());
        })
    }
}

// Plan and card.

/// A change somebody wants to make.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub class: Class,
    pub key: String,
    pub label: String,
    pub after: Value,
    /// Set by measuring within this range (brightness, white balance): `after` is only the goal.
    pub adjust: Option<(u32, u32)>,
    /// Linked changes are put back together.
    pub group: Option<String>,
    pub temporary: bool,
    /// A sentence the card shows under the row (why this is not exactly what was asked for).
    pub note: Option<String>,
}

impl Proposal {
    pub fn set(class: Class, key: &str, label: &str, after: Value) -> Proposal {
        Proposal {
            class,
            key: key.to_string(),
            label: label.to_string(),
            after,
            adjust: None,
            group: None,
            temporary: false,
            note: None,
        }
    }

    pub fn ddc(rules: &Rules, code: u8, after: u32) -> Proposal {
        Proposal::set(
            Class::MonitorDdc,
            &format!("ddc:0x{code:02X}"),
            &rules.ddc_label(code),
            Value::Num(after),
        )
    }

    pub fn adjusted(mut self, lo: u32, hi: u32) -> Proposal {
        self.adjust = Some((lo, hi));
        self
    }

    pub fn linked(mut self, group: &str) -> Proposal {
        self.group = Some(group.to_string());
        self
    }
}

#[derive(Debug, Clone)]
pub struct PlanRow {
    pub proposal: Proposal,
    pub before: Value,
    pub max: Option<u32>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub action: String,
    pub device: Device,
    pub rows: Vec<PlanRow>,
}

/// A plan the person confirmed. Only [`Plan::confirm`] makes one.
#[derive(Debug, Clone)]
pub struct Confirmed(Plan);

impl Plan {
    /// Check every proposal and read its current value from the device. A change that would change nothing is left
    /// out; one the engine will not make stays in the plan with its reason, so the card can say why.
    pub fn build(
        rules: &Rules,
        set: &mut WriterSet,
        action: &str,
        device: &Device,
        proposals: Vec<Proposal>,
    ) -> Plan {
        let mut rows = Vec::new();
        for p in proposals {
            let refuse = |why: String, p: Proposal| PlanRow {
                proposal: p,
                before: Value::None,
                max: None,
                refused: Some(why),
            };
            if let Err(e) = rules.check(p.class, &p.key) {
                rows.push(refuse(e.to_string(), p));
                continue;
            }
            let Some(w) = set.get(p.class) else {
                rows.push(refuse("this device cannot be changed from here".into(), p));
                continue;
            };
            if let Err(e) = w.check(&p.key, &p.after) {
                rows.push(refuse(e.to_string(), p));
                continue;
            }
            match w.read(&p.key) {
                Err(e) => rows.push(refuse(
                    format!(
                        "its current value cannot be read, so it could not be put back ({e:#})"
                    ),
                    p,
                )),
                Ok((before, max)) => {
                    if let Some(why) = above_max(&p.after, max) {
                        rows.push(refuse(why, p));
                        continue;
                    }
                    if p.adjust.is_none() && w.same(&p.key, &before, &p.after) {
                        continue;
                    }
                    rows.push(PlanRow {
                        proposal: p,
                        before,
                        max,
                        refused: None,
                    });
                }
            }
        }
        Plan {
            action: action.to_string(),
            device: device.clone(),
            rows,
        }
    }

    pub fn has_refusals(&self) -> bool {
        self.rows.iter().any(|r| r.refused.is_some())
    }

    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|r| r.refused.is_some())
    }

    /// What the card shows for this plan, as one line per row: device, kind, setting, before and after. A card
    /// confirms a plan only when the plan still reads exactly like this.
    pub fn fingerprint(&self) -> String {
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|r| {
                format!(
                    "{}|{}|{}|{:?}|{:?}|{:?}|{:?}",
                    r.proposal.class.key(),
                    r.proposal.key,
                    r.refused.is_some(),
                    r.before,
                    r.proposal.after,
                    r.proposal.adjust,
                    r.proposal.group
                )
            })
            .collect();
        format!("{}|{}|{}", self.device.key, self.action, rows.join(";"))
    }

    /// The person confirmed the card that showed this plan. The proof is made only by the card's own confirm
    /// ([`Card::confirmed`]) and is bound to what the card showed: a plan whose "before" values moved since the card
    /// was drawn is refused. Rows the engine refused are never applied.
    pub fn confirm(self, shown: &CardShown) -> Result<Confirmed, Refusal> {
        if shown.plans.contains(&self.fingerprint()) {
            Ok(Confirmed(self))
        } else {
            Err(Refusal(
                "the settings changed after the card was shown, so it must be shown again".into(),
            ))
        }
    }
}

/// Proof that a Changes card was shown and confirmed. Only [`Card::confirmed`] makes one.
#[derive(Debug, Clone)]
pub struct CardShown {
    plans: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CardRow {
    pub setting: String,
    pub before: String,
    pub after: String,
    pub note: Option<String>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CardKind {
    pub title: String,
    pub rows: Vec<CardRow>,
}

#[derive(Debug, Clone)]
pub struct CardDevice {
    pub name: String,
    pub kinds: Vec<CardKind>,
}

/// The "Changes" card: setting, before -> after, grouped by device and kind.
#[derive(Debug, Clone)]
pub struct Card {
    pub devices: Vec<CardDevice>,
    /// What each plan on this card looked like when it was drawn (`Plan::fingerprint`).
    shown: Vec<String>,
}

impl Card {
    /// The confirm button of the card was pressed: the proof every plan on the card needs to be applied. The card
    /// is the only way to get one, so nothing is applied that was never laid out for the person.
    pub fn confirmed(&self) -> CardShown {
        CardShown {
            plans: self.shown.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.devices.iter().all(|d| d.kinds.is_empty())
    }

    /// A card for putting one earlier change back on again ("Redo"): the same row, before and after.
    pub fn of_entry(e: &Entry, t: &Texts, rules: &Rules) -> Card {
        let mut card = Card {
            devices: Vec::new(),
            shown: vec![redo_fingerprint(e)],
        };
        card.devices.push(CardDevice {
            name: e.device_name.clone(),
            kinds: vec![CardKind {
                title: t.get(&rules.title_key(e.class)),
                rows: vec![CardRow {
                    setting: e.label.clone(),
                    before: e.before.show(t),
                    after: e.redo_value().show(t),
                    note: None,
                    refused: None,
                }],
            }],
        });
        card
    }

    pub fn of(plans: &[&Plan], rules: &Rules, t: &Texts) -> Card {
        let mut card = Card {
            devices: Vec::new(),
            shown: plans.iter().map(|p| p.fingerprint()).collect(),
        };
        for p in plans {
            let at = card
                .devices
                .iter()
                .position(|d| d.name == p.device.name)
                .unwrap_or_else(|| {
                    card.devices.push(CardDevice {
                        name: p.device.name.clone(),
                        kinds: vec![],
                    });
                    card.devices.len() - 1
                });
            for r in &p.rows {
                let title = t.get(&rules.title_key(r.proposal.class));
                let dev = &mut card.devices[at];
                let ki = dev
                    .kinds
                    .iter()
                    .position(|k| k.title == title)
                    .unwrap_or_else(|| {
                        dev.kinds.push(CardKind {
                            title,
                            rows: vec![],
                        });
                        dev.kinds.len() - 1
                    });
                let after = match r.proposal.adjust {
                    Some(_) => t.get("changes_by_measuring"),
                    None => r.proposal.after.show(t),
                };
                dev.kinds[ki].rows.push(CardRow {
                    setting: r.proposal.label.clone(),
                    before: r.before.show(t),
                    after,
                    note: r.proposal.note.clone().or_else(|| {
                        r.proposal
                            .group
                            .as_ref()
                            .map(|_| t.get("changes_linked_note"))
                    }),
                    refused: r.refused.clone(),
                });
            }
        }
        card
    }
}

/// What a card for a "Redo" shows, so the proof of that card fits only that row.
fn redo_fingerprint(e: &Entry) -> String {
    format!(
        "redo|{}|{}|{}|{:?}",
        e.id,
        e.device_key,
        e.key,
        e.redo_value()
    )
}

impl CardShown {
    fn allows_redo(&self, e: &Entry) -> bool {
        self.plans.contains(&redo_fingerprint(e))
    }
}

// Apply.

/// A value above the largest the device reported for the setting.
fn above_max(value: &Value, max: Option<u32>) -> Option<String> {
    match (value, max) {
        (Value::Num(n), Some(m)) if *n > m => Some(format!(
            "{n} is above the largest value, {m}, that the device reports"
        )),
        _ => None,
    }
}

/// The change that did not stick, and what was done before it.
#[derive(Debug, Clone)]
pub struct Stopped {
    pub entry: u64,
    pub label: String,
    pub why: String,
}

#[derive(Debug, Default)]
pub struct ApplyOutcome {
    pub applied: Vec<u64>,
    /// Set when a change was not kept: nothing after it was tried, and the person is offered to put back `applied`
    /// (and the failed one).
    pub stopped: Option<Stopped>,
    /// Rows the engine refused, as "label: reason".
    pub skipped: Vec<String>,
}

#[derive(Debug, Default)]
pub struct PutBackOutcome {
    pub done: Vec<u64>,
    pub failed: Vec<(u64, String)>,
    /// What the monitor's save did after the put-back (a put-back must be kept too, or the monitor starts again with
    /// the values that were just taken off).
    pub kept: Option<Kept>,
}

/// What "make it stick" did for a monitor's changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// No monitor setting was written since the last save (or the device has nothing to save).
    NotNeeded,
    /// The monitor was told to keep its settings and every value read back as written; the log's note says which.
    Saved(Option<String>),
    /// The save is not available for this monitor, and why in plain words (no save command listed, switched off).
    Unavailable(String),
    /// The save, or the read-back after it, failed.
    Failed(String),
}

struct Grant {
    entry: Option<u64>,
    row: PlanRow,
}

pub struct Applier<'a> {
    log: &'a mut ChangeLog,
    set: &'a mut WriterSet,
    session: String,
    action: String,
    device: Device,
    grants: Vec<Grant>,
    /// A monitor setting was written or put back since the monitor was last told to keep its settings.
    unsaved: bool,
    /// What the last [`Applier::finish`] did.
    pub kept: Option<Kept>,
}

impl<'a> Applier<'a> {
    pub fn new(
        log: &'a mut ChangeLog,
        set: &'a mut WriterSet,
        session: &str,
        action: &str,
        device: &Device,
    ) -> Result<Applier<'a>> {
        log.begin_session(session)?;
        Ok(Applier {
            log,
            set,
            session: session.to_string(),
            action: action.to_string(),
            device: device.clone(),
            grants: Vec::new(),
            unsaved: false,
            kept: None,
        })
    }

    /// Tell the monitor to keep its settings after this applier changed or put back some, then read every value back.
    /// Logged as an `action_only` row. The read-back does not prove survival of a power-off; the power test does.
    pub fn finish(&mut self) -> Kept {
        let k = self.keep_now();
        self.kept = Some(k.clone());
        k
    }

    fn keep_now(&mut self) -> Kept {
        if !self.unsaved {
            return Kept::NotNeeded;
        }
        if let Err(r) = Rules::load().check(Class::MonitorDdc, DDC_SAVE_KEY) {
            return Kept::Unavailable(r.0);
        }
        let save = Value::Switch(true);
        let Some(w) = self.set.get_ref(Class::MonitorDdc) else {
            return Kept::NotNeeded;
        };
        if let Err(r) = w.check(DDC_SAVE_KEY, &save) {
            return Kept::Unavailable(r.0);
        }
        let entry = Entry {
            id: 0,
            session: self.session.clone(),
            action: self.action.clone(),
            at: now_text(),
            class: Class::MonitorDdc,
            device_key: self.device.key.clone(),
            device_name: self.device.name.clone(),
            key: DDC_SAVE_KEY.to_string(),
            label: "Settings kept in the monitor".to_string(),
            before: Value::Switch(false),
            after: save.clone(),
            max: None,
            group: None,
            status: Status::Pending,
            temporary: false,
            preview: false,
            adjust: None,
            detail: None,
            note: None,
            reverted_at: None,
            source: None,
            kept_by: Keeper::Monitor,
            action_only: true,
        };
        let id = match self.log.add(entry) {
            Ok(id) => id,
            Err(e) => return Kept::Failed(format!("the change log could not be written ({e:#})")),
        };
        match self.write_logged(id, Class::MonitorDdc, DDC_SAVE_KEY, &save) {
            Ok(()) => {
                self.unsaved = false;
                Kept::Saved(self.log.get(id).and_then(|e| e.note.clone()))
            }
            Err(why) => Kept::Failed(why),
        }
    }

    fn entry_for(&self, row: &PlanRow, status: Status) -> Entry {
        let p = &row.proposal;
        Entry {
            id: 0,
            session: self.session.clone(),
            action: self.action.clone(),
            at: now_text(),
            class: p.class,
            device_key: self.device.key.clone(),
            device_name: self.device.name.clone(),
            key: p.key.clone(),
            label: p.label.clone(),
            before: row.before.clone(),
            after: p.after.clone(),
            max: row.max,
            group: p.group.clone(),
            status,
            temporary: p.temporary,
            preview: false,
            adjust: p.adjust,
            detail: None,
            note: None,
            reverted_at: None,
            source: Some(p.after.clone()),
            kept_by: p.class.keeper(),
            action_only: false,
        }
    }

    /// Write one value: log first, then write, then read back, then log the result.
    fn write_logged(
        &mut self,
        id: u64,
        class: Class,
        key: &str,
        value: &Value,
    ) -> Result<(), String> {
        let w = self
            .set
            .get(class)
            .ok_or_else(|| "no writer for this device".to_string())?;
        let detail = match w.write(key, value) {
            Ok(d) => d,
            Err(e) => {
                let why = format!("{e:#}");
                let _ = self.log.update(id, |e| {
                    e.status = Status::Failed;
                    e.note = Some(why.clone());
                });
                return Err(why);
            }
        };
        match w.verify(key, value, detail.as_deref()) {
            Ok(note) => {
                let v = w.settled(value, detail.as_deref());
                if class == Class::MonitorDdc && key != DDC_SAVE_KEY {
                    self.unsaved = true;
                }
                self.log
                    .update(id, |e| {
                        e.status = Status::Applied;
                        e.after = v;
                        e.detail = detail;
                        e.note = note;
                    })
                    .map_err(|e| format!("{e:#}"))?;
                Ok(())
            }
            Err(e) => {
                let why = format!("{e:#}");
                let d = detail;
                let _ = self.log.update(id, |e| {
                    e.status = Status::Failed;
                    e.detail = d;
                    e.note = Some(why.clone());
                });
                Err(why)
            }
        }
    }

    /// Apply a confirmed plan, one change at a time. A row set by measuring is only granted here (`adjust` makes the
    /// writes). The first change the device does not keep stops everything.
    pub fn apply(&mut self, plan: Confirmed) -> ApplyOutcome {
        let mut out = ApplyOutcome::default();
        for row in plan.0.rows {
            if let Some(why) = &row.refused {
                out.skipped.push(format!("{}: {why}", row.proposal.label));
                continue;
            }
            if row.proposal.adjust.is_some() {
                self.grants.push(Grant { entry: None, row });
                continue;
            }
            if let Some(why) = above_max(&row.proposal.after, row.max) {
                out.stopped = Some(Stopped {
                    entry: 0,
                    label: row.proposal.label.clone(),
                    why,
                });
                return out;
            }
            let entry = self.entry_for(&row, Status::Pending);
            let id = match self.log.add(entry) {
                Ok(id) => id,
                Err(e) => {
                    out.stopped = Some(Stopped {
                        entry: 0,
                        label: row.proposal.label.clone(),
                        why: format!(
                            "the change log could not be written, so nothing was changed ({e:#})"
                        ),
                    });
                    return out;
                }
            };
            match self.write_logged(
                id,
                row.proposal.class,
                &row.proposal.key,
                &row.proposal.after,
            ) {
                Ok(()) => out.applied.push(id),
                Err(why) => {
                    out.stopped = Some(Stopped {
                        entry: id,
                        label: row.proposal.label.clone(),
                        why,
                    });
                    return out;
                }
            }
        }
        // A plan with nothing set by measuring is complete here: the monitor keeps it now. With rows set by measuring
        // the caller's loop is not over yet, and it calls `finish` itself when it is.
        if self.grants.is_empty() {
            self.finish();
        }
        out
    }

    /// One step of a change set by measuring: only inside the range the card showed, checked, written, read back.
    /// The log keeps one row for the whole loop, with the value it started from.
    pub fn adjust(&mut self, key: &str, value: u32) -> Result<()> {
        let at = self
            .grants
            .iter()
            .position(|g| g.row.proposal.key == key)
            .with_context(|| format!("{key} was not on the confirmed card"))?;
        let (lo, hi) = self.grants[at].row.proposal.adjust.unwrap_or((0, 0));
        if value < lo || value > hi {
            bail!("{key}: {value} is outside the range {lo} to {hi} that was confirmed");
        }
        let class = self.grants[at].row.proposal.class;
        let v = Value::Num(value);
        if let Some(why) = above_max(&v, self.grants[at].row.max) {
            bail!("{key}: {why}");
        }
        if let Some(w) = self.set.get_ref(class)
            && let Err(e) = w.check(key, &v)
        {
            bail!("{e}");
        }
        let id = match self.grants[at].entry {
            Some(id) => id,
            None => {
                let e = self.entry_for(&self.grants[at].row, Status::Pending);
                let id = self.log.add(e)?;
                self.grants[at].entry = Some(id);
                id
            }
        };
        self.write_logged(id, class, key, &v).map_err(|why| {
            anyhow::anyhow!("{} was not kept: {why}", self.grants[at].row.proposal.label)
        })
    }

    /// A loop that adjusts by measuring stopped or failed: put back what it wrote and keep that, so the monitor never
    /// differs from both "before" and "after".
    pub fn abort(&mut self) -> Kept {
        let ids: Vec<u64> = self.grants.iter().filter_map(|g| g.entry).collect();
        if ids.is_empty() {
            return Kept::NotNeeded;
        }
        self.put_back(&ids).kept.unwrap_or(Kept::NotNeeded)
    }

    /// Put back the given log rows, newest first. A row already as it was is just marked. A row that cannot be
    /// put back is reported and the rest carry on, except the rest of its linked group.
    pub fn put_back(&mut self, ids: &[u64]) -> PutBackOutcome {
        let mut order: Vec<u64> = ids.to_vec();
        order.sort_unstable_by(|a, b| b.cmp(a));
        let mut out = PutBackOutcome::default();
        // A group is one screen's, in one visit: the same name in another visit or on another screen is not linked.
        let group_of = |e: &Entry| {
            e.group.as_ref().map(|g| {
                (
                    g.clone(),
                    e.device_key.clone(),
                    visit_of(&e.session).to_string(),
                )
            })
        };
        let mut broken_groups: Vec<(String, String, String)> = Vec::new();
        for id in order {
            let Some(e) = self.log.get(id).cloned() else {
                continue;
            };
            // The monitor's save has nothing to put back (and is sent again below when settings go back).
            if e.status == Status::Reverted || e.action_only {
                continue;
            }
            if let Some(g) = group_of(&e)
                && broken_groups.contains(&g)
            {
                out.failed
                    .push((id, "skipped: a linked change could not be put back".into()));
                continue;
            }
            match self.revert_one(&e) {
                Ok(()) => out.done.push(id),
                Err(why) => {
                    if let Some(g) = group_of(&e) {
                        broken_groups.push(g);
                    }
                    out.failed.push((id, why));
                }
            }
        }
        // Values put back must be kept too, or the monitor starts again with the ones that were just taken off.
        if self.unsaved {
            out.kept = Some(self.finish());
        }
        out
    }

    fn revert_one(&mut self, e: &Entry) -> Result<(), String> {
        let w = self
            .set
            .get(e.class)
            .ok_or_else(|| "that device is not connected".to_string())?;
        let now = w.read(&e.key).ok().map(|(v, _)| v);
        let already = now.is_some_and(|v| w.same(&e.key, &v, &e.before));
        if !already {
            w.restore(&e.key, &e.before, e.detail.as_deref())
                .map_err(|x| format!("{x:#}"))?;
            w.verify(&e.key, &e.before, None)
                .map_err(|x| format!("{x:#}"))?;
        }
        if e.class == Class::MonitorDdc {
            self.unsaved = true;
        }
        self.log.mark_reverted(e.id).map_err(|x| format!("{x:#}"))
    }

    /// Show one side of an applied change on the device, to compare ("Something looks wrong?"). It goes through the
    /// same allow-list, check and read-back as any change; the row itself stays as it is. The log remembers a preview
    /// that shows "before", so a visit that ends there can put "after" back.
    pub fn preview(&mut self, id: u64, side: Side) -> Result<()> {
        let e = self.log.get(id).cloned().context("no such change")?;
        if e.status != Status::Applied {
            bail!("only a change that is in effect can be previewed");
        }
        let value = match side {
            Side::Before => e.before.clone(),
            Side::After => e.after.clone(),
        };
        Rules::load()
            .check(e.class, &e.key)
            .map_err(anyhow::Error::from)?;
        let w = self
            .set
            .get(e.class)
            .context("that device is not connected")?;
        // Its own check: an installed profile is exactly what a preview shows, which the install check refuses.
        w.check_preview(&e.key, &value)
            .map_err(anyhow::Error::from)?;
        if side == Side::Before {
            self.log.f.previewing = Some(id);
            self.log.save()?;
        }
        w.preview(&e.key, &value, e.detail.as_deref())?;
        w.verify(&e.key, &value, None)?;
        if side == Side::After {
            self.log.f.previewing = None;
            self.log.save()?;
        }
        Ok(())
    }

    /// Switch a row back on after it was put back ("Redo"): the same change again, read back. It needs the proof of
    /// a card that showed this row ([`Card::of_entry`]). A profile is asked for again from the stick file, not from
    /// the installed copy that the put-back removed.
    pub fn redo(&mut self, id: u64, shown: &CardShown) -> Result<()> {
        let e = self.log.get(id).cloned().context("no such change")?;
        if e.status != Status::Reverted {
            bail!("that change is not put back");
        }
        if !shown.allows_redo(&e) {
            bail!("the card for this change was not shown");
        }
        let value = e.redo_value();
        let rules = Rules::load();
        rules.check(e.class, &e.key).map_err(anyhow::Error::from)?;
        let w = self
            .set
            .get(e.class)
            .context("that device is not connected")?;
        w.check(&e.key, &value).map_err(anyhow::Error::from)?;
        self.log.update(id, |x| {
            x.status = Status::Pending;
            x.reverted_at = None;
        })?;
        self.write_logged(id, e.class, &e.key, &value)
            .map_err(|why| anyhow::anyhow!("{} was not kept: {why}", e.label))?;
        // Switched on again: the monitor keeps it too.
        self.finish();
        Ok(())
    }
}
