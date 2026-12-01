//! Pre-checks that need no measuring: what could spoil a calibration, as UI text keys.

use crate::{data::MonitorFile, display::Display};

/// Text keys (in `data/ui/en.toml`) for every problem found on this display.
pub fn warnings(d: &Display, monitor: Option<&MonitorFile>) -> Vec<&'static str> {
    let mut w = Vec::new();
    if d.refresh_low() {
        w.push("warn_refresh_low");
    }
    if d.hdr.as_ref().is_some_and(|h| h.enabled) {
        w.push("warn_hdr_on");
    }
    if d.built_in {
        w.push("note_built_in_no_ddc");
    }
    if let Some(m) = monitor {
        if m.traps.oled_dims_static {
            w.push("warn_oled_dims_static");
        }
        if m.traps.local_dimming {
            w.push("warn_local_dimming");
        }
        if m.traps.needs_gamut_clamp {
            w.push("warn_needs_gamut_clamp");
        }
    }
    if cfg!(target_os = "macos") {
        // Automatic brightness is read from the system; True Tone and Night Shift cannot be read without private
        // calls, so they stay a plain reminder.
        if d.auto_brightness == Some(true) {
            w.push("warn_mac_auto_brightness_on");
        }
        w.push("warn_mac_true_tone");
    }
    w
}
