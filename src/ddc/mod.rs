//! DDC/CI: reads of any code, writes only through [`Ddc::write_checked`], which applies the safety policy, and the one
//! "Save Current Settings" command ([`Ddc::save_checked`]), sent only when the monitor lists it.
//!
//! Writing manufacturer codes (0xE0-0xFF) once locked a monitor's on-screen menu until a factory reset, so the
//! program never writes a code outside the standard list the monitor itself reports.

use crate::display::Display;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, time::Duration};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

/// Standard MCCS codes the program may write: brightness, contrast, colour preset, RGB gains, gamma.
pub const ALLOWED_WRITES: [u8; 7] = [0x10, 0x12, 0x14, 0x16, 0x18, 0x1A, 0x72];
/// Codes never written, even when a monitor file or capabilities string lists them: factory restore, geometry
/// resets, input select, key lock, OSD language and the unlock/overdrive registers of vendor menus.
pub const DENIED_WRITES: [u8; 11] = [
    0x04, 0x05, 0x08, 0x60, 0xCA, 0xCC, 0xD6, 0xE0, 0xE1, 0xEB, 0xEC,
];
/// Standard codes read by default.
pub const DEFAULT_READS: [u8; 12] = [
    0x10, 0x12, 0x14, 0x16, 0x18, 0x1A, 0x52, 0x6C, 0x6E, 0x70, 0x72, 0x8D,
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Caps {
    pub raw: String,
    pub model: Option<String>,
    /// Each listed VCP code with its listed values (empty when it lists none).
    pub vcp: BTreeMap<u8, Vec<u16>>,
    /// The commands the monitor lists in `cmds(...)` (01 get, 03 set, 0C save current settings, E3, F3 ...).
    #[serde(default)]
    pub cmds: Vec<u8>,
}

/// MCCS command "Save Current Settings": the monitor writes its present settings to its own memory.
pub const SAVE_COMMAND: u8 = 0x0C;

impl Caps {
    /// Whether the monitor says it can save its settings (command 0x0C in `cmds`).
    pub fn lists_save(&self) -> bool {
        self.cmds.contains(&SAVE_COMMAND)
    }
}

/// Parse a DDC capabilities string such as `(prot(monitor)model(X)vcp(10 12 14(01 05 0B) 16)mccs_ver(2.2))`.
pub fn parse_caps(raw: &str) -> Caps {
    fn section<'a>(s: &'a str, name: &str) -> Option<&'a str> {
        let at = s.find(&format!("{name}("))? + name.len() + 1;
        let mut depth = 1;
        for (i, c) in s[at..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&s[at..at + i]);
                    }
                }
                _ => {}
            }
        }
        None
    }
    let mut caps = Caps {
        raw: raw.to_string(),
        model: section(raw, "model").map(str::to_string),
        vcp: BTreeMap::new(),
        cmds: section(raw, "cmds")
            .map(|c| {
                c.split_whitespace()
                    .filter_map(|t| u8::from_str_radix(t, 16).ok())
                    .collect()
            })
            .unwrap_or_default(),
    };
    if let Some(v) = section(raw, "vcp") {
        let (mut cur, mut depth, mut tok) = (None::<u8>, 0, String::new());
        let flush = |tok: &mut String, cur: &mut Option<u8>, depth: i32, caps: &mut Caps| {
            if tok.is_empty() {
                return;
            }
            if let Ok(n) = u16::from_str_radix(tok, 16) {
                if depth == 0 {
                    *cur = Some(n as u8);
                    caps.vcp.entry(n as u8).or_default();
                } else if let Some(c) = cur {
                    caps.vcp.entry(*c).or_default().push(n);
                }
            }
            tok.clear();
        };
        for c in v.chars() {
            match c {
                '(' => {
                    flush(&mut tok, &mut cur, depth, &mut caps);
                    depth += 1;
                }
                ')' => {
                    flush(&mut tok, &mut cur, depth, &mut caps);
                    depth -= 1;
                }
                c if c.is_ascii_hexdigit() => tok.push(c),
                _ => flush(&mut tok, &mut cur, depth, &mut caps),
            }
        }
        flush(&mut tok, &mut cur, depth, &mut caps);
    }
    caps
}

#[derive(Debug, PartialEq, Eq)]
pub enum PolicyError {
    Denied(u8),
    Manufacturer(u8),
    NotStandard(u8),
    NoCapabilities(u8),
    NotListed(u8),
    NotInMonitorFile(u8),
    ValueNotListed(u8, u32),
    /// A monitor setting is a 16-bit number; anything larger is a mistake that must not wrap round to a real value.
    TooLarge(u8, u32),
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied(c) => write!(f, "code 0x{c:02X} is on the never-write list"),
            Self::Manufacturer(c) => write!(
                f,
                "code 0x{c:02X} is a manufacturer code; the program never writes those"
            ),
            Self::NotStandard(c) => write!(
                f,
                "code 0x{c:02X} is not one of the standard settings the program may change"
            ),
            Self::NoCapabilities(c) => write!(
                f,
                "the monitor's capability list is unknown, so code 0x{c:02X} cannot be checked"
            ),
            Self::NotListed(c) => write!(f, "this monitor does not list code 0x{c:02X}"),
            Self::NotInMonitorFile(c) => {
                write!(f, "the monitor's data file does not allow code 0x{c:02X}")
            }
            Self::TooLarge(c, v) => write!(
                f,
                "value {v} is larger than any monitor setting (code 0x{c:02X} takes 0 to {})",
                u16::MAX
            ),
            Self::ValueNotListed(c, v) => write!(
                f,
                "value {v} is not one of the values this monitor lists for code 0x{c:02X}"
            ),
        }
    }
}

impl std::error::Error for PolicyError {}

/// Whether a write of `value` to `code` is allowed. `monitor_allowed` is the monitor data file's `ddc_allowed`
/// list; it can only narrow the standard list, never widen it.
pub fn check_write(
    code: u8,
    value: u32,
    caps: Option<&Caps>,
    monitor_allowed: Option<&[u8]>,
) -> Result<(), PolicyError> {
    if DENIED_WRITES.contains(&code) {
        return Err(PolicyError::Denied(code));
    }
    if code >= 0xE0 {
        return Err(PolicyError::Manufacturer(code));
    }
    if !ALLOWED_WRITES.contains(&code) {
        return Err(PolicyError::NotStandard(code));
    }
    if value > u32::from(u16::MAX) {
        return Err(PolicyError::TooLarge(code, value));
    }
    let caps = caps.ok_or(PolicyError::NoCapabilities(code))?;
    let listed = caps.vcp.get(&code).ok_or(PolicyError::NotListed(code))?;
    if let Some(list) = monitor_allowed
        && !list.contains(&code)
    {
        return Err(PolicyError::NotInMonitorFile(code));
    }
    // The colour preset is a choice from a list; the other codes are ranges.
    if code == 0x14 && !listed.is_empty() && !listed.contains(&(value as u16)) {
        return Err(PolicyError::ValueNotListed(code, value));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Vcp {
    pub cur: u32,
    pub max: u32,
}

/// One monitor's DDC connection on this platform.
pub(crate) trait Port {
    fn read(&mut self, code: u8) -> Result<Vcp>;
    fn capabilities(&mut self) -> Result<String>;
    /// The raw write. Only [`Ddc::write_checked`] calls it.
    fn set(&mut self, code: u8, value: u32) -> Result<()>;
    /// The raw "Save Current Settings". Only [`Ddc::save_checked`] calls it.
    fn save(&mut self) -> Result<()>;
}

pub struct Ddc {
    port: Box<dyn Port>,
    pub caps: Option<Caps>,
}

impl Ddc {
    /// Open the DDC connection of one display. Built-in screens have none.
    pub fn open(display: &Display) -> Result<Ddc> {
        #[cfg(windows)]
        {
            let port: Box<dyn Port> = Box::new(win::WinPort::open(&display.gdi_name)?);
            Ok(Ddc { port, caps: None })
        }
        #[cfg(target_os = "macos")]
        {
            let port: Box<dyn Port> = Box::new(mac::MacPort::open(display)?);
            Ok(Ddc { port, caps: None })
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = display;
            bail!("DDC is not supported on this system")
        }
    }

    pub fn read(&mut self, code: u8) -> Result<Vcp> {
        self.port.read(code)
    }

    /// Ask the monitor for its capability string (several seconds on some monitors) and keep it.
    pub fn load_caps(&mut self) -> Result<&Caps> {
        let raw = self.port.capabilities()?;
        Ok(self.caps.insert(parse_caps(&raw)))
    }

    /// Write one standard setting after the policy check, then read it back. Fails when the read-back differs.
    /// The only raw write: the safe-change engine's monitor writer (`writers::DdcWriter`) is its only caller.
    pub(crate) fn write_checked(
        &mut self,
        code: u8,
        value: u32,
        monitor_allowed: Option<&[u8]>,
    ) -> Result<()> {
        check_write(code, value, self.caps.as_ref(), monitor_allowed)?;
        self.port.set(code, value)?;
        std::thread::sleep(Duration::from_millis(300));
        let back = self.port.read(code)?;
        if back.cur != value {
            bail!(
                "the monitor did not keep code 0x{code:02X}: wrote {value}, read back {}",
                back.cur
            );
        }
        Ok(())
    }

    /// Save the monitor's settings (MCCS 0x0C) when its capabilities list it, then wait: DDC/CI 1.1 section 4.5 asks for
    /// 200 ms at least. Only `writers::DdcWriter` calls it.
    pub(crate) fn save_checked(&mut self, settle_ms: u64) -> Result<()> {
        let Some(caps) = self.caps.as_ref() else {
            bail!(
                "the monitor's capability list is unknown, so the save command cannot be checked"
            );
        };
        if !caps.lists_save() {
            bail!("this monitor does not list the save command");
        }
        self.port.save()?;
        std::thread::sleep(Duration::from_millis(settle_ms));
        Ok(())
    }
}
