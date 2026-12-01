//! The writers of the safe-change engine: the only code that changes a monitor, a colour profile, the Windows
//! calibration loader or a refresh rate. Each is checked by `changes::Rules` and logged by `changes::Applier`.

use crate::{
    argyll,
    changes::{Class, DDC_SAVE_KEY, Refusal, Rules, SettingValue, Value, Writer},
    ddc::{self, Ddc},
    display::Display,
    loader, profile, setup_check, sys,
};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

// Monitor DDC.

/// A monitor's DDC link: the only caller of `Ddc::write_checked` and `Ddc::save_checked`.
pub struct DdcWriter {
    pub ddc: Ddc,
    /// The monitor data file's `ddc_allowed`, which can only narrow the standard list.
    pub allowed: Option<Vec<u8>>,
    /// The strategy for this monitor says to send the save command after the kit's changes (`persist::Resolved`).
    save: bool,
    /// The wait after the save command (`data/persist.toml`).
    settle_ms: u64,
    /// The values this writer wrote, last one per code: read again after the save.
    written: std::collections::BTreeMap<u8, u32>,
}

impl DdcWriter {
    pub fn new(ddc: Ddc, allowed: Option<Vec<u8>>, save: bool) -> DdcWriter {
        DdcWriter {
            ddc,
            allowed,
            save,
            settle_ms: crate::persist::settle_ms(),
            written: std::collections::BTreeMap::new(),
        }
    }
}

fn ddc_code(key: &str) -> Result<u8> {
    key.strip_prefix("ddc:0x")
        .and_then(|h| u8::from_str_radix(h, 16).ok())
        .with_context(|| format!("{key} is not a monitor setting"))
}

impl Writer for DdcWriter {
    fn class(&self) -> Class {
        Class::MonitorDdc
    }

    fn read(&mut self, key: &str) -> Result<(Value, Option<u32>)> {
        if key == DDC_SAVE_KEY {
            // The save is an action: there is nothing to read, so it always reads "not yet".
            return Ok((Value::Switch(false), None));
        }
        let v = self.ddc.read(ddc_code(key)?)?;
        Ok((Value::Num(v.cur), Some(v.max)))
    }

    fn check(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        if key == DDC_SAVE_KEY {
            if *value != Value::Switch(true) {
                return Err(Refusal("the save can only be sent".into()));
            }
            if !self.save {
                return Err(Refusal(
                    "the data for this monitor does not send the save command".into(),
                ));
            }
            return match &self.ddc.caps {
                Some(c) if c.lists_save() => Ok(()),
                Some(_) => Err(Refusal(
                    "this monitor does not list the save command".into(),
                )),
                None => Err(Refusal(
                    "the monitor's capability list is unknown, so the save command cannot be checked"
                        .into(),
                )),
            };
        }
        let code = ddc_code(key).map_err(|e| Refusal(e.to_string()))?;
        let Value::Num(n) = value else {
            return Err(Refusal("a monitor setting is a number".into()));
        };
        ddc::check_write(code, *n, self.ddc.caps.as_ref(), self.allowed.as_deref())?;
        Ok(())
    }

    fn write(&mut self, key: &str, value: &Value) -> Result<Option<String>> {
        if key == DDC_SAVE_KEY {
            self.ddc.save_checked(self.settle_ms)?;
            return Ok(None);
        }
        let (code, Value::Num(n)) = (ddc_code(key)?, value) else {
            bail!("a monitor setting is a number");
        };
        self.ddc.write_checked(code, *n, self.allowed.as_deref())?;
        self.written.insert(code, *n);
        Ok(None)
    }

    fn restore(&mut self, key: &str, before: &Value, _detail: Option<&str>) -> Result<()> {
        // The save has nothing to put back.
        if key == DDC_SAVE_KEY {
            return Ok(());
        }
        self.write(key, before).map(|_| ())
    }

    /// After the save every written value must still read back as written; a monitor that answers otherwise took the
    /// save wrongly.
    fn verify(
        &mut self,
        key: &str,
        wanted: &Value,
        _detail: Option<&str>,
    ) -> Result<Option<String>> {
        if key == DDC_SAVE_KEY {
            let mut seen = Vec::new();
            for (code, want) in self.written.clone() {
                let got = self.ddc.read(code)?.cur;
                if got != want {
                    bail!("after the save, 0x{code:02X} reads {got} instead of {want}");
                }
                seen.push(format!("0x{code:02X}={got}"));
            }
            return Ok(Some(format!("read back after saving: {}", seen.join(", "))));
        }
        let (got, _) = self.read(key)?;
        if self.same(key, wanted, &got) {
            Ok(None)
        } else {
            bail!("read back {got:?} instead of {wanted:?}")
        }
    }

    fn snapshot(&mut self, rules: &Rules) -> Vec<SettingValue> {
        let listed: Vec<u8> = match &self.ddc.caps {
            Some(c) => ddc::DEFAULT_READS
                .iter()
                .copied()
                .filter(|k| c.vcp.contains_key(k))
                .collect(),
            None => Vec::new(),
        };
        listed
            .into_iter()
            .filter_map(|code| {
                let v = self.ddc.read(code).ok()?;
                Some(SettingValue {
                    class: Class::MonitorDdc,
                    key: format!("ddc:0x{code:02X}"),
                    label: rules.ddc_label(code),
                    value: Value::Num(v.cur),
                    max: Some(v.max),
                    kept_by: Class::MonitorDdc.keeper(),
                })
            })
            .collect()
    }
}

// Colour profile.

/// How often and how long to wait before an installed profile that the system does not report yet is called wrong.
const PROFILE_REREADS: u32 = 5;
const PROFILE_REREAD_MS: u64 = 400;

/// The colour profile a display uses for the current user.
pub struct ProfileWriter {
    pub display: Display,
    pub argyll_no: Option<u32>,
    /// The SDR profile as it was just before an HDR profile was installed: the read-back checks that the HDR change
    /// left it alone. None until an HDR profile is written.
    pub sdr_guard: Option<Option<PathBuf>>,
    /// What happened on the way that the person should be able to read in the change log (for example why the
    /// Mac's own colour-profile route was not used). Taken by the next read-back.
    pub notes: Vec<String>,
}

/// Whether a profile of this name is already in the folder the system loads profiles from.
pub fn installed_copy_exists(name: &str) -> bool {
    #[cfg(windows)]
    return profile::color_dir().is_ok_and(|d| d.join(name).exists());
    #[cfg(target_os = "macos")]
    return crate::colorsync::profiles_dir().is_ok_and(|d| d.join(name).exists());
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = name;
        false
    }
}

fn file_name_of(v: &Value) -> Option<String> {
    match v {
        Value::Text(p) => Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase()),
        _ => None,
    }
}

impl ProfileWriter {
    /// Install the profile for the current user and make it this display's profile. Returns the installed copy.
    fn install(&mut self, source: &Path) -> Result<PathBuf> {
        #[cfg(target_os = "macos")]
        if let Ok(id) = self.display.gdi_name.parse::<u32>() {
            match crate::colorsync::install(id, source) {
                Ok(copy) => return Ok(copy),
                // The colour tools take over, and the change log says why the Mac's own route was not used.
                Err(e) => self.notes.push(format!(
                    "ColorSync did not take the profile ({e:#}); the colour tools installed it instead"
                )),
            }
        }
        let n = self
            .argyll_no
            .context("the colour tools do not know this screen")?;
        let r = argyll::run(
            "dispwin",
            &argyll::dispwin_install_args(n, source),
            0,
            |_| {},
        )?;
        if !r.ok() {
            bail!("the colour tools could not install the profile");
        }
        #[cfg(windows)]
        return Ok(
            profile::color_dir()?.join(source.file_name().context("profile has no file name")?)
        );
        #[cfg(not(windows))]
        Ok(source.to_path_buf())
    }

    /// The installed copy of a stick profile, by file name, in the folder the system loads profiles from.
    fn installed_path(&self, source: &Path) -> Option<PathBuf> {
        let name = source.file_name()?;
        #[cfg(windows)]
        return profile::color_dir().ok().map(|d| d.join(name));
        #[cfg(target_os = "macos")]
        return crate::colorsync::profiles_dir().ok().map(|d| d.join(name));
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = name;
            None
        }
    }

    /// Load the installed profile's curves into the screen now (`dispwin -L`).
    fn reload(&self) -> Result<()> {
        let n = self
            .argyll_no
            .context("the colour tools do not know this screen")?;
        let r = argyll::run("dispwin", &[format!("-d{n}"), "-L".into()], 0, |_| {})?;
        if !r.ok() {
            bail!("the colour tools could not load the screen's curves");
        }
        Ok(())
    }

    /// Whether the screen shows its installed profile's curves now (a read-back; see `setup_check`).
    fn curves(&self) -> Result<setup_check::Curves> {
        let n = self
            .argyll_no
            .context("the colour tools do not know this screen")?;
        let cfg = setup_check::config()?;
        Ok(setup_check::read_curves(&cfg, n))
    }

    /// On a chip where loading curves is known to do nothing, a "loaded" read-back is no proof: say so in the log.
    fn no_op_note(&self) -> Option<String> {
        let cfg = setup_check::config().ok()?;
        (cfg!(target_os = "macos")
            && cfg.no_op_chip(&self.display.computer, &setup_check::chip()))
        .then(|| {
            "this chip is known not to load curves (Apple forum thread 819331): only a measurement proves it"
                .to_string()
        })
    }

    /// Take an installed profile off the display and put an earlier one (or the system's own) back.
    /// Show the screen with no curves at all (`dispwin -c`): where it was before the before/after toggle began.
    fn clear_curves(&self) -> Result<()> {
        let n = self
            .argyll_no
            .context("the colour tools do not know this screen")?;
        let r = argyll::run("dispwin", &[format!("-d{n}"), "-c".into()], 0, |_| {})?;
        if !r.ok() {
            bail!("the colour tools could not clear the screen's curves");
        }
        Ok(())
    }

    fn uninstall(&self, installed: &Path, previous: Option<&Path>) -> Result<()> {
        #[cfg(target_os = "macos")]
        if let Ok(id) = self.display.gdi_name.parse::<u32>() {
            return crate::colorsync::uninstall(id, installed, previous);
        }
        let n = self
            .argyll_no
            .context("that screen is not connected to the colour tools")?;
        let r = argyll::run(
            "dispwin",
            &argyll::dispwin_uninstall_args(n, installed),
            0,
            |_| {},
        )?;
        if !r.ok() {
            bail!("the colour tools could not remove it");
        }
        if let Some(prev) = previous.filter(|p| p.is_file()) {
            profile::set_current(&self.display, prev)?;
        }
        Ok(())
    }
}

impl Writer for ProfileWriter {
    fn class(&self) -> Class {
        Class::OsProfile
    }

    fn read(&mut self, key: &str) -> Result<(Value, Option<u32>)> {
        if key == "hdr_profile" {
            // The profile used while HDR is on: a separate list from the SDR one, which this key never touches.
            return Ok((
                match profile::current_hdr(&self.display)? {
                    Some(p) => Value::Text(p.display().to_string()),
                    None => Value::None,
                },
                None,
            ));
        }
        if key.starts_with("curves") {
            // Whether the screen holds the curves of the profile the system uses: a lost calibration reads "off".
            return match self.curves()? {
                setup_check::Curves::Loaded(_) | setup_check::Curves::NoCurves => {
                    Ok((Value::Switch(true), None))
                }
                setup_check::Curves::NotLoaded => Ok((Value::Switch(false), None)),
                setup_check::Curves::Unknown(why) => bail!("{why}"),
            };
        }
        let v = match profile::current(&self.display)? {
            Some(p) => Value::Text(p.display().to_string()),
            None => Value::None,
        };
        Ok((v, None))
    }

    fn check(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        if key.starts_with("curves") {
            return match value {
                Value::Switch(true) => Ok(()),
                _ => Err(Refusal("the curves can only be loaded again".into())),
            };
        }
        let Value::Text(p) = value else {
            return Err(Refusal("a profile is a file".into()));
        };
        let path = Path::new(p);
        if !path.is_file() {
            return Err(Refusal(format!("the profile file {p} is not there")));
        }
        if key == "hdr_profile" {
            if !cfg!(windows) {
                return Err(Refusal("an HDR profile is a Windows feature".into()));
            }
            // Only a profile that carries the HDR numbers Windows needs, and an HDR screen to put it on.
            let bytes = std::fs::read(path).map_err(|e| Refusal(e.to_string()))?;
            crate::mhc2::read_info(&bytes)
                .map_err(|e| Refusal(format!("that file is not an HDR profile: {e:#}")))?;
            if !crate::hdr::hdr_on_now(&self.display) {
                return Err(Refusal(
                    "HDR is off on this screen; turn it on in Windows first".into(),
                ));
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if installed_copy_exists(&name) {
                return Err(Refusal(format!(
                    "a profile named {name} is already in the system's colour folder; it is left alone"
                )));
            }
            return Ok(());
        }
        // Switching to a profile that is already installed (day and night) is the point of that key.
        if key == "profile_switch" {
            return Ok(());
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if installed_copy_exists(&name) {
            return Err(Refusal(format!(
                "a profile named {name} is already in the system's colour folder; it is left alone"
            )));
        }
        Ok(())
    }

    fn preview(&mut self, key: &str, value: &Value, _detail: Option<&str>) -> Result<()> {
        // Showing an installed profile means the screen's curves must change too, not only which profile the system
        // lists for it: switch, load the curves, and check they show.
        if matches!(key, "profile" | "profile_switch")
            && let Value::Text(p) = value
        {
            profile::set_current(&self.display, Path::new(p))?;
            self.reload()?;
            if self.curves()? == setup_check::Curves::NotLoaded {
                bail!("the profile was switched but the screen does not show its curves");
            }
            return Ok(());
        }
        self.restore(key, value, None)
    }

    fn check_preview(&self, key: &str, value: &Value) -> Result<(), Refusal> {
        // A preview shows a profile that is already installed (the earlier one, or the one that was put in).
        if key == "profile" {
            return self.check("profile_switch", value);
        }
        self.check(key, value)
    }

    fn write(&mut self, key: &str, value: &Value) -> Result<Option<String>> {
        if key.starts_with("curves") {
            self.reload()?;
            return Ok(None);
        }
        let Value::Text(p) = value else {
            bail!("a profile is a file");
        };
        if key == "hdr_profile" {
            self.sdr_guard = Some(profile::current(&self.display)?);
            let installed = profile::install_hdr(&self.display, Path::new(p))?;
            return Ok(Some(installed.display().to_string()));
        }
        if key == "profile_switch" {
            // Already installed: make it the screen's profile and load its curves. Not installed on this computer
            // yet (the stick came from another one): install it, which does the same.
            let source = Path::new(p);
            match self.installed_path(source).filter(|i| i.is_file()) {
                Some(installed) => {
                    profile::set_current(&self.display, &installed)?;
                    self.reload()?;
                }
                None => {
                    self.install(source)?;
                }
            }
            return Ok(None);
        }
        let installed = self.install(Path::new(p))?;
        Ok(Some(installed.display().to_string()))
    }

    fn restore(&mut self, key: &str, before: &Value, detail: Option<&str>) -> Result<()> {
        // A lost calibration that was loaded again is not put back to lost; a preview that was left showing the
        // uncalibrated curves goes back to the installed profile's.
        if key == "curves_preview" {
            // Back to what the screen showed before the toggle began: its calibration, or none at all.
            return match before {
                Value::Switch(false) => self.clear_curves(),
                _ => self.reload(),
            };
        }
        if key == "hdr_profile" {
            // The installed file stays; only the display's HDR association goes back.
            let previous = match before {
                Value::Text(p) => Some(PathBuf::from(p)),
                _ => None,
            };
            let installed = detail.map(PathBuf::from).unwrap_or_default();
            return profile::restore_hdr(&self.display, &installed, previous.as_deref());
        }
        if key.starts_with("curves") {
            return Ok(());
        }
        let previous = match before {
            Value::Text(p) => Some(PathBuf::from(p)),
            _ => None,
        };
        match detail {
            // Put back for good: take the installed copy off and bring the earlier profile back.
            Some(installed) => self.uninstall(Path::new(installed), previous.as_deref()),
            // A preview: only switch which installed profile the display uses.
            None => match previous {
                Some(p) => {
                    profile::set_current(&self.display, &p)?;
                    if key == "profile_switch" {
                        self.reload()?;
                    }
                    Ok(())
                }
                None => bail!("cannot show the display with no profile of its own"),
            },
        }
    }

    fn settled(&self, wanted: &Value, detail: Option<&str>) -> Value {
        detail.map_or_else(|| wanted.clone(), |d| Value::Text(d.to_string()))
    }

    fn same(&self, _key: &str, a: &Value, b: &Value) -> bool {
        match (file_name_of(a), file_name_of(b)) {
            (Some(x), Some(y)) => x == y,
            _ => a == b,
        }
    }

    // Reading the display's default profile straight after an install is not reliable on every system, so a
    // finished install is confirmed by the installed copy being there; a different profile in use is noted.
    fn verify(
        &mut self,
        key: &str,
        wanted: &Value,
        detail: Option<&str>,
    ) -> Result<Option<String>> {
        if key.starts_with("curves") {
            return match self.curves()? {
                setup_check::Curves::Loaded(_) | setup_check::Curves::NoCurves => {
                    Ok(self.no_op_note())
                }
                // A screen that showed no calibration before the toggle is put back to showing none.
                setup_check::Curves::NotLoaded if *wanted == Value::Switch(false) => Ok(None),
                other => bail!("the screen still does not show the saved curves ({other:?})"),
            };
        }
        if key == "hdr_profile" {
            // The HDR list must now hold the new profile, and the SDR profile must be exactly what it was.
            let (got, _) = self.read(key)?;
            let want = detail.map_or_else(|| wanted.clone(), |d| Value::Text(d.to_string()));
            if !self.same(key, &want, &got) {
                bail!("Windows reports {got:?} as the HDR profile, not {want:?}");
            }
            if let Some(before) = self.sdr_guard.take() {
                let now = profile::current(&self.display)?;
                if now != before {
                    bail!("the SDR profile changed ({before:?} to {now:?}); it must not");
                }
            }
            return Ok(None);
        }
        let Some(installed) = detail else {
            let (got, _) = self.read(key)?;
            if !self.same(key, wanted, &got) {
                bail!("the display uses {got:?}, not {wanted:?}");
            }
            // A switch also has to show: the curves now on the screen are the new profile's.
            if key == "profile_switch" {
                return match self.curves()? {
                    setup_check::Curves::NotLoaded => {
                        bail!("the profile was switched but the screen does not show its curves")
                    }
                    _ => Ok(self.no_op_note()),
                };
            }
            return Ok(None);
        };
        if !Path::new(installed).is_file() {
            bail!("the installed profile {installed} is not there");
        }
        // The system may take a moment to report the new default, so it is asked again before it is called wrong.
        // A mismatch that stays is an error (the engine stops and offers the put-back); only on a chip where the
        // read-back is known to be no proof (`no_op_note`) is it a note.
        let want = Value::Text(installed.to_string());
        let mut got = self.read(key)?.0;
        for _ in 0..PROFILE_REREADS {
            if self.same(key, &want, &got) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(PROFILE_REREAD_MS));
            got = self.read(key)?.0;
        }
        let mut notes = std::mem::take(&mut self.notes);
        if !self.same(key, &want, &got) {
            if let Some(n) = self.no_op_note() {
                notes.push(format!(
                    "the system still reports a different profile as the display's default ({n})"
                ));
            } else {
                bail!("the system reports {got:?} as the display's profile, not {want:?}");
            }
        }
        Ok((!notes.is_empty()).then(|| notes.join("; ")))
    }

    fn snapshot(&mut self, _rules: &Rules) -> Vec<SettingValue> {
        self.read("profile")
            .map(|(value, max)| SettingValue {
                class: Class::OsProfile,
                key: "profile".into(),
                label: "Colour profile".into(),
                value,
                max,
                kept_by: Class::OsProfile.keeper(),
            })
            .into_iter()
            .collect()
    }
}

// Windows calibration loader.

pub struct LoaderWriter;

impl Writer for LoaderWriter {
    fn class(&self) -> Class {
        Class::OsLoader
    }

    fn read(&mut self, _key: &str) -> Result<(Value, Option<u32>)> {
        let on = loader::state().context("the loader state cannot be read here")?;
        Ok((Value::Switch(on), None))
    }

    fn check(&self, _key: &str, value: &Value) -> Result<(), Refusal> {
        match value {
            Value::Switch(_) => Ok(()),
            _ => Err(Refusal("the loader is on or off".into())),
        }
    }

    fn write(&mut self, _key: &str, value: &Value) -> Result<Option<String>> {
        let Value::Switch(on) = value else {
            bail!("the loader is on or off");
        };
        loader::set_state(*on)?;
        Ok(None)
    }

    fn snapshot(&mut self, _rules: &Rules) -> Vec<SettingValue> {
        loader::state()
            .map(|on| SettingValue {
                class: Class::OsLoader,
                key: "loader".into(),
                label: "Windows calibration loader".into(),
                value: Value::Switch(on),
                max: None,
                kept_by: Class::OsLoader.keeper(),
            })
            .into_iter()
            .collect()
    }
}

// Refresh rate.

/// The refresh rate of one screen, found by key on every use: display numbers can be reissued in another order after a
/// restart and would reach the wrong screen.
pub struct RefreshWriter {
    key: String,
    instance: String,
}

impl RefreshWriter {
    pub fn for_display(d: &Display) -> RefreshWriter {
        RefreshWriter {
            key: crate::naming::Naming::load().screen_key(d),
            instance: d.instance.clone(),
        }
    }

    /// The screen's name for the system's refresh call, found now.
    fn current_name(&self) -> Result<(String, f64)> {
        let list = crate::display::list()?;
        let d = crate::naming::Naming::load()
            .find(&list, &self.key, &self.instance)
            .context("that screen is not connected")?;
        Ok((d.gdi_name.clone(), d.refresh_hz))
    }
}

impl Writer for RefreshWriter {
    fn class(&self) -> Class {
        Class::OsRefresh
    }

    fn read(&mut self, _key: &str) -> Result<(Value, Option<u32>)> {
        let (_, hz) = self.current_name()?;
        Ok((Value::Num(hz.round() as u32), None))
    }

    fn check(&self, _key: &str, value: &Value) -> Result<(), Refusal> {
        match value {
            Value::Num(hz) if (20..=1000).contains(hz) => Ok(()),
            _ => Err(Refusal("a refresh rate is between 20 and 1000 Hz".into())),
        }
    }

    fn write(&mut self, _key: &str, value: &Value) -> Result<Option<String>> {
        let Value::Num(hz) = value else {
            bail!("a refresh rate is a number");
        };
        let (name, _) = self.current_name()?;
        sys::set_refresh(&name, *hz)?;
        Ok(None)
    }

    fn snapshot(&mut self, _rules: &Rules) -> Vec<SettingValue> {
        self.read("refresh")
            .map(|(value, max)| SettingValue {
                class: Class::OsRefresh,
                key: "refresh".into(),
                label: "Refresh rate".into(),
                value,
                max,
                kept_by: Class::OsRefresh.keeper(),
            })
            .into_iter()
            .collect()
    }
}
