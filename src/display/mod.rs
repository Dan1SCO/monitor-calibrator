//! Display detection: what is plugged in, its EDID, refresh rate and HDR state. Read-only.

use crate::edid::Edid;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HdrState {
    pub supported: bool,
    /// HDR is what the screen is showing now.
    pub enabled: bool,
    /// Windows drives the screen in its wide-colour SDR mode (not HDR): the monitor's own controls work as usual.
    #[serde(default)]
    pub wide_colour: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Display {
    /// Name the system uses: `\\.\DISPLAY1` on Windows, the CoreGraphics id on a Mac.
    pub gdi_name: String,
    /// Name to show: the EDID model name, or the system's friendly name.
    pub name: String,
    pub edid: Option<Edid>,
    /// The system's instance id for this monitor (tells apart two identical monitors).
    pub instance: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    /// Laptop or all-in-one panel: no DDC, brightness is set by hand.
    pub built_in: bool,
    pub refresh_hz: f64,
    /// Highest refresh the display offers at the current size.
    pub max_refresh_hz: f64,
    /// Windows advanced colour / HDR, Mac HDR. None when it cannot be read.
    pub hdr: Option<HdrState>,
    /// Pixels per point of the system's scaling for this display (1.0 = no scaling). 0 when unknown.
    #[serde(default)]
    pub scale: f64,
    /// Windows: the display adapter (LUID) and source id colour management addresses this display by.
    #[serde(default)]
    pub win_adapter: i64,
    #[serde(default)]
    pub win_source: u32,
    /// Mac: whether "Automatically adjust brightness" is on for this display. None when unknown.
    #[serde(default)]
    pub auto_brightness: Option<bool>,
    /// A built-in screen: the computer's own model name and chip (for example "MacBook Air Apple M5"), which is
    /// what tells one built-in panel from another. Empty for an external screen.
    #[serde(default)]
    pub computer: String,
}

impl Display {
    /// Stable id of the monitor itself (vendor, product, serial), the same on any port. Two identical monitors share
    /// one id; [`Display::instance`] tells them apart for the length of a session and is stored beside it.
    pub fn monitor_id(&self) -> String {
        match &self.edid {
            Some(e) => e.monitor_id(),
            None => self.gdi_name.replace(['\\', '.'], ""),
        }
    }

    /// The scale to turn pixels into points, never zero.
    pub fn scale_or_1(&self) -> f32 {
        if self.scale > 0.0 {
            self.scale as f32
        } else {
            1.0
        }
    }

    /// True when the display runs below its best refresh rate (a display can silently drop to 59 Hz).
    pub fn refresh_low(&self) -> bool {
        self.max_refresh_hz > 0.0
            && self.refresh_hz > 0.0
            && self.refresh_hz < self.max_refresh_hz - 1.5
    }
}

/// The display a backup was made for: the same monitor id on the same connection. When that connection is gone, the
/// monitor is still found if it is the only one with this id; among identical monitors a different connection is
/// not a match (None), because the put-back would reach the other monitor.
pub fn find_saved<'a>(list: &'a [Display], id: &str, instance: &str) -> Option<&'a Display> {
    let same: Vec<&Display> = list.iter().filter(|d| d.monitor_id() == id).collect();
    match same.iter().find(|d| d.instance == instance) {
        Some(d) => Some(*d),
        None if same.len() == 1 => Some(same[0]),
        None => None,
    }
}

/// Switch HDR on or off for one screen (its system name), as the switch in the system's display settings does.
/// Windows only; elsewhere the person uses the system's own switch.
pub fn set_hdr(gdi_name: &str, on: bool) -> Result<()> {
    #[cfg(windows)]
    return win::set_hdr(gdi_name, on);
    #[cfg(not(windows))]
    {
        let _ = (gdi_name, on);
        anyhow::bail!("HDR is switched in the system's display settings on this computer")
    }
}

/// List the active displays.
pub fn list() -> Result<Vec<Display>> {
    #[cfg(windows)]
    return win::list();
    #[cfg(target_os = "macos")]
    return mac::list();
    #[cfg(not(any(windows, target_os = "macos")))]
    anyhow::bail!("display detection is not supported on this system")
}
