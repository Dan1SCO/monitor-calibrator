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
    pub enabled: bool,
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
}

impl Display {
    pub fn monitor_id(&self) -> String {
        let Some(e) = &self.edid else {
            return self.gdi_name.replace(['\\', '.'], "");
        };
        // Two monitors of one model often share a placeholder serial; the instance id then tells them apart.
        let placeholder = e.serial_text.as_deref().is_none_or(str::is_empty)
            && matches!(e.serial_number, 0 | 0x0101_0101);
        if placeholder && !self.instance.is_empty() {
            format!("{}-{}", e.monitor_id(), self.instance)
        } else {
            e.monitor_id()
        }
    }

    /// True when the display runs below its best refresh rate (a display can silently drop to 59 Hz).
    pub fn refresh_low(&self) -> bool {
        self.max_refresh_hz > 0.0
            && self.refresh_hz > 0.0
            && self.refresh_hz < self.max_refresh_hz - 1.5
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
