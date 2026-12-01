//! macOS detection: CoreGraphics for the display list and modes, `ioreg` (read-only) for each display's EDID.

use super::Display;
use crate::edid::{Edid, bytes_from_hex};
use anyhow::{Result, bail};
use std::{ffi::c_void, process::Command};

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CgPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CgSize {
    w: f64,
    h: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayVendorNumber(id: u32) -> u32;
    fn CGDisplayModelNumber(id: u32) -> u32;
    fn CGDisplayIsBuiltin(id: u32) -> i32;
    fn CGDisplayIsMain(id: u32) -> i32;
    fn CGDisplayBounds(id: u32) -> CgRect;
    fn CGDisplayCopyDisplayMode(id: u32) -> *mut c_void;
    fn CGDisplayCopyAllDisplayModes(id: u32, options: *const c_void) -> *const c_void;
    fn CGDisplayModeGetRefreshRate(mode: *const c_void) -> f64;
    fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: *const c_void) -> usize;
    fn CGDisplayModeRelease(mode: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(a: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(a: *const c_void, i: isize) -> *const c_void;
    fn CFRelease(o: *const c_void);
}

/// Every EDID that `ioreg` exposes (external displays; a built-in panel has none).
fn ioreg_edids() -> Vec<Edid> {
    let Ok(out) = Command::new("ioreg")
        .args(["-lw0", "-r", "-k", "IODisplayEDID"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once("\"IODisplayEDID\" = ").map(|(_, hex)| hex))
        .filter_map(|hex| Edid::parse(&bytes_from_hex(hex)))
        .collect()
}

pub fn list() -> Result<Vec<Display>> {
    let mut ids = [0u32; 32];
    let mut count = 0u32;
    // SAFETY: `ids` holds 32 entries, the maximum passed.
    if unsafe { CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) } != 0 {
        bail!("CGGetActiveDisplayList failed");
    }
    let edids = ioreg_edids();
    let mut out = Vec::new();
    for &id in &ids[..count as usize] {
        // SAFETY: plain CoreGraphics queries on an id the system just returned; every mode copy is released.
        let (vendor, model, built_in, main, b, refresh, w, h, max) = unsafe {
            let mode = CGDisplayCopyDisplayMode(id);
            let (refresh, w, h) = if mode.is_null() {
                (0.0, 0, 0)
            } else {
                let r = (
                    CGDisplayModeGetRefreshRate(mode),
                    CGDisplayModeGetPixelWidth(mode),
                    CGDisplayModeGetPixelHeight(mode),
                );
                CGDisplayModeRelease(mode);
                r
            };
            let mut max = refresh;
            let all = CGDisplayCopyAllDisplayModes(id, std::ptr::null());
            if !all.is_null() {
                for i in 0..CFArrayGetCount(all) {
                    let m = CFArrayGetValueAtIndex(all, i);
                    if CGDisplayModeGetPixelWidth(m) == w && CGDisplayModeGetPixelHeight(m) == h {
                        max = f64::max(max, CGDisplayModeGetRefreshRate(m));
                    }
                }
                CFRelease(all);
            }
            (
                CGDisplayVendorNumber(id),
                CGDisplayModelNumber(id),
                CGDisplayIsBuiltin(id) != 0,
                CGDisplayIsMain(id) != 0,
                CGDisplayBounds(id),
                refresh,
                w,
                h,
                max,
            )
        };
        let edid = edids.iter().find(|e| {
            let pnp = e
                .vendor
                .bytes()
                .fold(0u32, |a, c| (a << 5) | u32::from(c - b'A' + 1));
            pnp == vendor && u32::from(e.product) == model
        });
        let name = edid.and_then(|e| e.name.clone()).unwrap_or_else(|| {
            if built_in {
                "Built-in display".to_string()
            } else {
                format!("Display {id}")
            }
        });
        out.push(Display {
            gdi_name: id.to_string(),
            name,
            edid: edid.cloned(),
            instance: id.to_string(),
            x: b.origin.x as i32,
            y: b.origin.y as i32,
            width: w as u32,
            height: h as u32,
            primary: main,
            built_in,
            refresh_hz: refresh,
            max_refresh_hz: max,
            hdr: None,
        });
    }
    Ok(out)
}
