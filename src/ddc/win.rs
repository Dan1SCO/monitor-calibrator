//! Windows DDC/CI through dxva2 (the same calls as `reference/ddc.ps1`).

use super::{Port, Vcp};
use anyhow::{Result, bail};
use windows::Win32::{
    Devices::Display::{
        CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitor,
        GetCapabilitiesStringLength, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR,
        SaveCurrentSettings, SetVCPFeature,
    },
    Foundation::{HANDLE, LPARAM, RECT, TRUE},
    Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
};

pub struct WinPort {
    handle: HANDLE,
}

unsafe extern "system" fn collect(
    hm: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> windows::core::BOOL {
    // SAFETY: `data` is the address of the Vec passed to EnumDisplayMonitors below.
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(hm);
    TRUE
}

impl WinPort {
    pub fn open(gdi_name: &str) -> Result<WinPort> {
        let mut mons: Vec<HMONITOR> = Vec::new();
        // SAFETY: the callback only pushes into `mons`, which outlives the call.
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut mons as isize));
        }
        for hm in mons {
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            // SAFETY: cbSize is set for the EX structure.
            let name = unsafe {
                if !GetMonitorInfoW(hm, (&raw mut mi).cast()).as_bool() {
                    continue;
                }
                let end = mi
                    .szDevice
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(mi.szDevice.len());
                String::from_utf16_lossy(&mi.szDevice[..end])
            };
            if name != gdi_name {
                continue;
            }
            let mut n = 0u32;
            // SAFETY: out-parameter and a buffer of the size the first call reports.
            unsafe {
                if GetNumberOfPhysicalMonitorsFromHMONITOR(hm, &mut n).is_err() || n == 0 {
                    bail!("{gdi_name} does not offer DDC/CI (no physical monitor handle)");
                }
                let mut pm = vec![PHYSICAL_MONITOR::default(); n as usize];
                GetPhysicalMonitorsFromHMONITOR(hm, &mut pm)?;
                for extra in &pm[1..] {
                    let _ = DestroyPhysicalMonitor(extra.hPhysicalMonitor);
                }
                return Ok(WinPort {
                    handle: pm[0].hPhysicalMonitor,
                });
            }
        }
        bail!("{gdi_name} is not an active display")
    }
}

impl Drop for WinPort {
    fn drop(&mut self) {
        // SAFETY: the handle came from GetPhysicalMonitorsFromHMONITOR and is released once.
        unsafe {
            let _ = DestroyPhysicalMonitor(self.handle);
        }
    }
}

impl Port for WinPort {
    fn read(&mut self, code: u8) -> Result<Vcp> {
        let (mut cur, mut max) = (0u32, 0u32);
        // SAFETY: valid handle and out-parameters.
        let ok = unsafe {
            GetVCPFeatureAndVCPFeatureReply(self.handle, code, None, &mut cur, Some(&mut max))
        };
        if ok == 0 {
            bail!("the monitor did not answer for code 0x{code:02X}");
        }
        Ok(Vcp { cur, max })
    }

    fn capabilities(&mut self) -> Result<String> {
        let mut len = 0u32;
        // SAFETY: valid handle; the buffer has the length the monitor reported.
        unsafe {
            if GetCapabilitiesStringLength(self.handle, &mut len) == 0 {
                bail!("the monitor does not report capabilities");
            }
            let mut buf = vec![0u8; len as usize];
            if CapabilitiesRequestAndCapabilitiesReply(self.handle, &mut buf) == 0 {
                bail!("reading the monitor's capabilities failed");
            }
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            Ok(String::from_utf8_lossy(&buf[..end]).into_owned())
        }
    }

    fn set(&mut self, code: u8, value: u32) -> Result<()> {
        // SAFETY: valid handle. Only Ddc::write_checked calls this, after the policy check.
        if unsafe { SetVCPFeature(self.handle, code, value) } == 0 {
            bail!("the monitor refused to set code 0x{code:02X}");
        }
        Ok(())
    }

    fn save(&mut self) -> Result<()> {
        // SAFETY: valid handle. Only Ddc::save_checked calls this, after the capability check. The call takes about
        // 200 ms to return (Microsoft's documentation of SaveCurrentSettings).
        if unsafe { SaveCurrentSettings(self.handle) } == 0 {
            bail!("the monitor did not accept the save command");
        }
        Ok(())
    }
}
