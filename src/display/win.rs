//! Windows detection through DisplayConfig, the registry EDID copy and EnumDisplaySettings. Read-only.

use super::{Display, HdrState};
use crate::edid::Edid;
use anyhow::{Result, bail};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
            DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
            DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
            DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
            DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
            DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
            QueryDisplayConfig,
        },
        Foundation::{ERROR_SUCCESS, POINT},
        Graphics::Gdi::{
            DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, MONITOR_DEFAULTTONEAREST,
            MonitorFromPoint,
        },
        System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW},
        UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
    },
    core::PCWSTR,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

/// `\\?\DISPLAY#MSI3CB0#5&2c2c0b0f&0&UID4353#{guid}` -> the registry EDID value of that monitor.
fn read_edid(device_path: &str) -> Option<Vec<u8>> {
    let mut parts = device_path.trim_start_matches(r"\\?\").split('#');
    let (class, hw, inst) = (parts.next()?, parts.next()?, parts.next()?);
    let key = wide(&format!(
        r"SYSTEM\CurrentControlSet\Enum\{class}\{hw}\{inst}\Device Parameters"
    ));
    let value = wide("EDID");
    let mut buf = vec![0u8; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the buffers outlive the call and `len` is the buffer size in bytes.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    (rc == ERROR_SUCCESS).then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn modes_of(device: &str) -> (i32, i32, u32, u32, f64, f64) {
    let dev = wide(device);
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: `dm` is a valid DEVMODEW with dmSize set; `dev` is NUL-terminated.
    unsafe {
        if !EnumDisplaySettingsW(PCWSTR(dev.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
            return (0, 0, 0, 0, 0.0, 0.0);
        }
        let pos = dm.Anonymous1.Anonymous2.dmPosition;
        let (w, h, f) = (
            dm.dmPelsWidth,
            dm.dmPelsHeight,
            f64::from(dm.dmDisplayFrequency),
        );
        let mut max = f;
        let mut i = 0;
        let mut m = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        while EnumDisplaySettingsW(
            PCWSTR(dev.as_ptr()),
            windows::Win32::Graphics::Gdi::ENUM_DISPLAY_SETTINGS_MODE(i),
            &mut m,
        )
        .as_bool()
        {
            if m.dmPelsWidth == w && m.dmPelsHeight == h {
                max = max.max(f64::from(m.dmDisplayFrequency));
            }
            i += 1;
        }
        (pos.x, pos.y, w, h, f, max)
    }
}

/// The system's scaling of the monitor under the middle of a display (1.0 = 96 dpi). 1.0 when it cannot be read.
fn scale_at(x: i32, y: i32, w: u32, h: u32) -> f64 {
    let pt = POINT {
        x: x + (w / 2) as i32,
        y: y + (h / 2) as i32,
    };
    let (mut dx, mut dy) = (96u32, 96u32);
    // SAFETY: plain calls with out-parameters.
    let ok = unsafe {
        let m = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok()
    };
    if ok && dx > 0 {
        f64::from(dx) / 96.0
    } else {
        1.0
    }
}

/// `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2` (Windows 11 24H2 and later; not in the `windows` crate this build pins).
#[repr(C)]
struct AdvancedColourInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Bit 0 HDR supported, bit 1 HDR switched on by the person, bit 2 wide colour supported, bit 3 wide colour on.
    value: u32,
    colour_encoding: u32,
    bits_per_channel: u32,
    /// 0 SDR, 1 wide colour (SDR), 2 HDR.
    active_mode: u32,
}

const DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2: i32 = 15;
const DEVICE_INFO_SET_HDR_STATE: i32 = 16;
const COLOUR_MODE_WIDE: u32 = 1;
const COLOUR_MODE_HDR: u32 = 2;

/// The colour mode Windows drives this target in now; None on a Windows that does not know the query.
fn active_colour_mode(adapter: windows::Win32::Foundation::LUID, id: u32) -> Option<u32> {
    let mut info = AdvancedColourInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2),
            size: size_of::<AdvancedColourInfo2>() as u32,
            adapterId: adapter,
            id,
        },
        value: 0,
        colour_encoding: 0,
        bits_per_channel: 0,
        active_mode: 0,
    };
    // SAFETY: the struct starts with a header whose size and type match it.
    let rc = unsafe { DisplayConfigGetDeviceInfo(&mut info.header) };
    (rc == 0).then_some(info.active_mode)
}

/// `DISPLAYCONFIG_SET_HDR_STATE`: the HDR switch of Windows' display settings.
#[repr(C)]
struct SetHdrState {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Bit 0: HDR on.
    value: u32,
}

/// Switch HDR on or off for the screen with this system name, as the switch in Windows' display settings does.
/// On a Windows without that switch's own call, the older "advanced colour" switch is used.
pub fn set_hdr(gdi_name: &str, on: bool) -> Result<()> {
    let (mut np, mut nm) = (0u32, 0u32);
    // SAFETY: plain out-parameters.
    let rc = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) };
    if rc != ERROR_SUCCESS {
        bail!("GetDisplayConfigBufferSizes failed: {}", rc.0);
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
    // SAFETY: buffers have the sizes GetDisplayConfigBufferSizes asked for.
    let rc = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            paths.as_mut_ptr(),
            &mut nm,
            modes.as_mut_ptr(),
            None,
        )
    };
    if rc != ERROR_SUCCESS {
        bail!("QueryDisplayConfig failed: {}", rc.0);
    }
    for p in &paths[..np as usize] {
        let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: the struct starts with a header whose size and type match it.
        if unsafe { DisplayConfigGetDeviceInfo(&mut src.header) } != 0
            || from_wide(&src.viewGdiDeviceName) != gdi_name
        {
            continue;
        }
        let hdr = SetHdrState {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DEVICE_INFO_SET_HDR_STATE),
                size: size_of::<SetHdrState>() as u32,
                adapterId: p.targetInfo.adapterId,
                id: p.targetInfo.id,
            },
            value: u32::from(on),
        };
        // SAFETY: the struct starts with a header whose size and type match it.
        if unsafe { DisplayConfigSetDeviceInfo(&hdr.header) } == 0 {
            return Ok(());
        }
        let mut old = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                size: size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32,
                adapterId: p.targetInfo.adapterId,
                id: p.targetInfo.id,
            },
            ..Default::default()
        };
        old.Anonymous.value = u32::from(on);
        // SAFETY: as above.
        let rc = unsafe { DisplayConfigSetDeviceInfo(&old.header) };
        if rc != 0 {
            bail!("Windows refused to switch HDR (error {rc})");
        }
        return Ok(());
    }
    bail!("that screen is not connected")
}

pub fn list() -> Result<Vec<Display>> {
    let (mut np, mut nm) = (0u32, 0u32);
    // SAFETY: plain out-parameters.
    let rc = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) };
    if rc != ERROR_SUCCESS {
        bail!("GetDisplayConfigBufferSizes failed: {}", rc.0);
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
    // SAFETY: buffers have the sizes GetDisplayConfigBufferSizes asked for.
    let rc = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            paths.as_mut_ptr(),
            &mut nm,
            modes.as_mut_ptr(),
            None,
        )
    };
    if rc != ERROR_SUCCESS {
        bail!("QueryDisplayConfig failed: {}", rc.0);
    }
    let mut out = Vec::new();
    for p in &paths[..np as usize] {
        let header = |kind, size, adapter, id| DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: kind,
            size: size as u32,
            adapterId: adapter,
            id,
        };
        let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: header(
                DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(),
                p.sourceInfo.adapterId,
                p.sourceInfo.id,
            ),
            ..Default::default()
        };
        let mut tgt = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: header(
                DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(),
                p.targetInfo.adapterId,
                p.targetInfo.id,
            ),
            ..Default::default()
        };
        let mut ac = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: header(
                DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(),
                p.targetInfo.adapterId,
                p.targetInfo.id,
            ),
            ..Default::default()
        };
        // SAFETY: each struct starts with a header whose size and type match the struct.
        let (rs, rt, ra) = unsafe {
            (
                DisplayConfigGetDeviceInfo(&mut src.header),
                DisplayConfigGetDeviceInfo(&mut tgt.header),
                DisplayConfigGetDeviceInfo(&mut ac.header),
            )
        };
        if rs != 0 {
            continue;
        }
        let gdi_name = from_wide(&src.viewGdiDeviceName);
        let device_path = from_wide(&tgt.monitorDevicePath);
        let edid = read_edid(&device_path).and_then(|b| Edid::parse(&b));
        let friendly = from_wide(&tgt.monitorFriendlyDeviceName);
        let name = edid
            .as_ref()
            .and_then(|e| e.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or(if friendly.is_empty() {
                gdi_name.clone()
            } else {
                friendly
            });
        let (x, y, width, height, refresh_hz, max_refresh_hz) = modes_of(&gdi_name);
        // SAFETY: reading the bit-field union of a struct the call filled in.
        let bits = unsafe { ac.Anonymous.value };
        // "Advanced colour enabled" is also set while Windows drives the screen in its wide-colour SDR mode, which
        // is not HDR. The newer query names the mode that is active; where it answers, only that counts.
        let (enabled, wide_colour) =
            match active_colour_mode(p.targetInfo.adapterId, p.targetInfo.id) {
                Some(mode) => (mode == COLOUR_MODE_HDR, mode == COLOUR_MODE_WIDE),
                None => (bits & 2 != 0, false),
            };
        let hdr = (rt == 0 && ra == 0).then_some(HdrState {
            supported: bits & 1 != 0,
            enabled,
            wide_colour,
        });
        // The built-in panel of a laptop is an internal connection: 0x80000000 = internal, 6 = LVDS, 11 = eDP,
        // 13 = embedded UDI.
        const INTERNAL: i32 = 0x8000_0000_u32 as i32;
        let built_in = matches!(p.targetInfo.outputTechnology.0, 6 | 11 | 13 | INTERNAL);
        let instance = device_path
            .trim_start_matches(r"\\?\")
            .split('#')
            .nth(2)
            .unwrap_or_default()
            .to_string();
        out.push(Display {
            gdi_name,
            name,
            edid,
            instance,
            x,
            y,
            width,
            height,
            primary: x == 0 && y == 0,
            built_in,
            refresh_hz,
            max_refresh_hz,
            hdr,
            scale: scale_at(x, y, width, height),
            win_adapter: (i64::from(p.targetInfo.adapterId.HighPart) << 32)
                | i64::from(p.targetInfo.adapterId.LowPart),
            win_source: p.sourceInfo.id,
            ..Display::default()
        });
    }
    out.sort_by(|a, b| a.gdi_name.cmp(&b.gdi_name));
    Ok(out)
}
