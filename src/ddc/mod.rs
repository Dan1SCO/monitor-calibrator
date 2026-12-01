//! DDC/CI: reads of any code, writes only through [`Ddc::write_checked`], which applies the safety policy.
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
/// The codes the program actually writes (brightness and the three gains): the only ones it saves and puts back.
/// Colour preset (0x14) is not here: putting it back would reload the preset and undo the values just restored.
pub const CHANGED_CODES: [u8; 4] = [0x10, 0x16, 0x18, 0x1A];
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
}

pub struct Ddc {
    port: Box<dyn Port>,
    pub caps: Option<Caps>,
}

/// A saved setting, for restore.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Saved {
    pub code: u8,
    pub value: u32,
    pub max: u32,
}

impl Ddc {
    /// Open the DDC connection of one display. Built-in screens have none.
    pub fn open(display: &Display) -> Result<Ddc> {
        #[cfg(windows)]
        let port: Box<dyn Port> = Box::new(win::WinPort::open(&display.gdi_name)?);
        #[cfg(target_os = "macos")]
        let port: Box<dyn Port> = Box::new(mac::MacPort::open(display)?);
        #[cfg(not(any(windows, target_os = "macos")))]
        let port: Box<dyn Port> = {
            let _ = display;
            bail!("DDC is not supported on this system")
        };
        Ok(Ddc { port, caps: None })
    }

    pub fn read(&mut self, code: u8) -> Result<Vcp> {
        self.port.read(code)
    }

    /// Ask the monitor for its capability string (several seconds on some monitors) and keep it.
    pub fn load_caps(&mut self) -> Result<&Caps> {
        let raw = self.port.capabilities()?;
        Ok(self.caps.insert(parse_caps(&raw)))
    }

    /// Read the settings the program changes (brightness and the gains) that this monitor lists and its data file
    /// allows, so they can be put back. Needs the caps loaded.
    pub fn backup(&mut self, monitor_allowed: Option<&[u8]>) -> Vec<Saved> {
        let listed: Vec<u8> = self
            .caps
            .as_ref()
            .map(|c| {
                CHANGED_CODES
                    .iter()
                    .copied()
                    .filter(|k| c.vcp.contains_key(k))
                    .filter(|k| monitor_allowed.is_none_or(|a| a.contains(k)))
                    .collect()
            })
            .unwrap_or_default();
        listed
            .into_iter()
            .filter_map(|code| {
                self.port.read(code).ok().map(|v| Saved {
                    code,
                    value: v.cur,
                    max: v.max,
                })
            })
            .collect()
    }

    /// Write one standard setting after the policy check, then read it back. Fails when the read-back differs.
    pub fn write_checked(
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

    /// Put saved settings back: only the codes the program changes, only those whose value differs now, and a code
    /// that fails does not stop the rest. Returns one plain line for each that failed.
    pub fn restore(&mut self, saved: &[Saved], monitor_allowed: Option<&[u8]>) -> Vec<String> {
        let mut failed = Vec::new();
        for s in saved
            .iter()
            .filter(|s| CHANGED_CODES.contains(&s.code))
            .filter(|s| monitor_allowed.is_none_or(|a| a.contains(&s.code)))
        {
            if self.port.read(s.code).is_ok_and(|v| v.cur == s.value) {
                continue;
            }
            if let Err(e) = self.write_checked(s.code, s.value, monitor_allowed) {
                failed.push(format!("code 0x{:02X}: {e:#}", s.code));
            }
        }
        failed
    }
}
