//! macOS detection: CoreGraphics for the display list and modes, `ioreg` (read-only) for each display's EDID.

use super::{Display, HdrState};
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
    fn CGDisplaySerialNumber(id: u32) -> u32;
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
    fn CFStringCreateWithCString(alloc: *const c_void, s: *const u8, enc: u32) -> *const c_void;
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

/// What `system_profiler` says of one display: the ids and name that stand in for an EDID on Apple Silicon (which
/// does not list EDID bytes), and whether automatic brightness is on.
struct Profiled {
    vendor: u32,
    product: u32,
    name: String,
    auto_brightness: Option<bool>,
}

fn profiled_displays() -> Vec<Profiled> {
    let Ok(out) = Command::new("system_profiler")
        .args(["SPDisplaysDataType", "-json"])
        .output()
    else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return Vec::new();
    };
    let hex = |d: &serde_json::Value, k: &str| {
        d.get(k)
            .and_then(|x| x.as_str())
            .and_then(|s| u32::from_str_radix(s, 16).ok())
    };
    v["SPDisplaysDataType"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|gpu| gpu["spdisplays_ndrvs"].as_array().into_iter().flatten())
        .filter_map(|d| {
            Some(Profiled {
                vendor: hex(d, "_spdisplays_display-vendor-id")?,
                product: hex(d, "_spdisplays_display-product-id")?,
                name: d["_name"].as_str().unwrap_or_default().to_string(),
                auto_brightness: d["spdisplays_ambient_brightness"]
                    .as_str()
                    .map(|s| s == "spdisplays_yes"),
            })
        })
        .collect()
}

/// The Mac's own model name and chip, for example "MacBook Air Apple M5" (what tells one built-in panel from another).
fn computer_name() -> String {
    let Ok(out) = Command::new("system_profiler")
        .args(["SPHardwareDataType", "-json"])
        .output()
    else {
        return String::new();
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return String::new();
    };
    let h = &v["SPHardwareDataType"][0];
    format!(
        "{} {}",
        h["machine_name"].as_str().unwrap_or_default(),
        h["chip_type"].as_str().unwrap_or_default()
    )
    .trim()
    .to_string()
}

pub fn list() -> Result<Vec<Display>> {
    let mut ids = [0u32; 32];
    let mut count = 0u32;
    // SAFETY: `ids` holds 32 entries, the maximum passed.
    if unsafe { CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) } != 0 {
        bail!("CGGetActiveDisplayList failed");
    }
    let edids = ioreg_edids();
    let profiled = profiled_displays();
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
        let real = edids.iter().find(|e| {
            let pnp = e
                .vendor
                .bytes()
                .fold(0u32, |a, c| (a << 5) | u32::from(c - b'A' + 1));
            pnp == vendor && u32::from(e.product) == model
        });
        let prof = profiled
            .iter()
            .find(|p| p.vendor == vendor && p.product == model);
        // Apple Silicon lists no EDID bytes, so a monitor is identified by the ids CoreGraphics gives (the same three
        // facts an EDID starts with) and matched to its data file on those.
        let edid = real.cloned().unwrap_or_else(|| {
            // SAFETY: plain query on an id the system just returned.
            let serial = unsafe { CGDisplaySerialNumber(id) };
            Edid::from_ids(vendor, model, serial, prof.map(|p| p.name.clone()))
        });
        let name = edid
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| prof.map(|p| p.name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| {
                if built_in {
                    "Built-in display".to_string()
                } else {
                    format!("Display {id}")
                }
            });
        // Points on the desktop (CoreGraphics bounds) against pixels of the current mode.
        let scale = if b.size.w > 0.0 {
            w as f64 / b.size.w
        } else {
            1.0
        };
        out.push(Display {
            gdi_name: id.to_string(),
            name,
            edid: Some(edid),
            instance: id.to_string(),
            x: b.origin.x as i32,
            y: b.origin.y as i32,
            width: w as u32,
            height: h as u32,
            primary: main,
            built_in,
            refresh_hz: refresh,
            max_refresh_hz: max,
            hdr: hdr_state(id),
            scale,
            auto_brightness: prof.and_then(|p| p.auto_brightness),
            computer: if built_in {
                computer_name()
            } else {
                String::new()
            },
            ..Display::default()
        });
    }
    Ok(out)
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const u8) -> *mut c_void;
    fn sel_registerName(name: *const u8) -> *mut c_void;
    fn objc_msgSend();
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

/// Whether macOS can show this display in high dynamic range and whether it is doing so now, from the screen's
/// extended-range values (above 1.0 means room above white). None when the screen cannot be found.
fn hdr_state(id: u32) -> Option<HdrState> {
    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgUsize = unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize;
    type MsgIdx = unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
    type MsgKey = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
    type MsgU32 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
    type MsgF64 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64;
    // SAFETY: the Objective-C runtime calls below follow the documented signatures of `[NSScreen screens]`,
    // `-count`, `-objectAtIndex:`, `-deviceDescription`, `-objectForKey:`, `-unsignedIntValue` and the two extended
    // dynamic range properties; objc_msgSend is cast to each call's own type. Nothing is retained or released here.
    unsafe {
        let sel = |n: &str| sel_registerName(format!("{n}\0").as_ptr());
        let send0: Msg0 = std::mem::transmute(objc_msgSend as *const ());
        let send_n: MsgUsize = std::mem::transmute(objc_msgSend as *const ());
        let send_idx: MsgIdx = std::mem::transmute(objc_msgSend as *const ());
        let send_key: MsgKey = std::mem::transmute(objc_msgSend as *const ());
        let send_u32: MsgU32 = std::mem::transmute(objc_msgSend as *const ());
        let send_f64: MsgF64 = std::mem::transmute(objc_msgSend as *const ());
        let class = objc_getClass(c"NSScreen".as_ptr().cast());
        if class.is_null() {
            return None;
        }
        let screens = send0(class, sel("screens"));
        if screens.is_null() {
            return None;
        }
        let key = CFStringCreateWithCString(
            std::ptr::null(),
            c"NSScreenNumber".as_ptr().cast(),
            0x0800_0100,
        );
        let mut found = None;
        for i in 0..send_n(screens, sel("count")) {
            let screen = send_idx(screens, sel("objectAtIndex:"), i);
            let description = send0(screen, sel("deviceDescription"));
            let number = send_key(description, sel("objectForKey:"), key.cast_mut());
            if !number.is_null() && send_u32(number, sel("unsignedIntValue")) == id {
                let potential = send_f64(
                    screen,
                    sel("maximumPotentialExtendedDynamicRangeColorComponentValue"),
                );
                let now = send_f64(
                    screen,
                    sel("maximumExtendedDynamicRangeColorComponentValue"),
                );
                found = Some(HdrState {
                    supported: potential > 1.0,
                    enabled: now > 1.0,
                    wide_colour: false,
                });
                break;
            }
        }
        CFRelease(key);
        found
    }
}
