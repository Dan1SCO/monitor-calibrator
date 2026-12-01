//! macOS DDC/CI.
//!
//! Apple Silicon: the private `IOAVService` calls that `m1ddc` uses (the same calls the crate `ddc-macos` cannot make,
//! because it only speaks the Intel IOI2C route). Intel Macs and built-in screens have no route here, so the program
//! falls back to guided on-screen-menu steps: DDC is never required.
//!
//! The private calls can change in a macOS update. Every failure ends as a plain message, never a crash, and writes
//! still pass through `Ddc::write_checked` (the same policy as Windows).
//!
//! NOT VERIFIED on hardware: the Mac this was built on has no external display. The enumeration of DDC services was
//! run; the packet exchange follows the DDC/CI standard and `m1ddc`'s framing.

use super::{Port, Vcp};
use crate::display::Display;
use anyhow::{Result, bail};

pub struct MacPort {
    #[cfg(target_arch = "aarch64")]
    av: av::Service,
}

impl MacPort {
    pub fn open(display: &Display) -> Result<MacPort> {
        if display.built_in {
            bail!("a built-in screen has no DDC; set its brightness with the brightness keys");
        }
        #[cfg(target_arch = "aarch64")]
        {
            Ok(MacPort {
                av: av::Service::open_external()?,
            })
        }
        #[cfg(not(target_arch = "aarch64"))]
        bail!(
            "changing monitor settings from the program is only available on Apple Silicon Macs; the program will guide you through the monitor's own menu"
        )
    }
}

impl Port for MacPort {
    fn read(&mut self, code: u8) -> Result<Vcp> {
        #[cfg(target_arch = "aarch64")]
        return self.av.read(code);
        #[cfg(not(target_arch = "aarch64"))]
        {
            let _ = code;
            bail!("DDC is not available here")
        }
    }
    fn capabilities(&mut self) -> Result<String> {
        #[cfg(target_arch = "aarch64")]
        return self.av.capabilities();
        #[cfg(not(target_arch = "aarch64"))]
        bail!("DDC is not available here")
    }
    fn set(&mut self, code: u8, value: u32) -> Result<()> {
        #[cfg(target_arch = "aarch64")]
        return self.av.set(code, value);
        #[cfg(not(target_arch = "aarch64"))]
        {
            let _ = (code, value);
            bail!("DDC is not available here")
        }
    }
    fn save(&mut self) -> Result<()> {
        #[cfg(target_arch = "aarch64")]
        return self.av.save();
        #[cfg(not(target_arch = "aarch64"))]
        bail!("DDC is not available here")
    }
}

#[cfg(target_arch = "aarch64")]
mod av {
    use super::Vcp;
    use anyhow::{Result, bail};
    use std::{ffi::c_void, thread::sleep, time::Duration};

    type Io = u32;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const u8) -> *mut c_void;
        fn IOServiceGetMatchingServices(main: u32, matching: *mut c_void, it: *mut Io) -> i32;
        fn IOIteratorNext(it: Io) -> Io;
        fn IOObjectRelease(o: Io) -> i32;
        fn IORegistryEntryCreateCFProperty(
            entry: Io,
            key: *const c_void,
            alloc: *const c_void,
            options: u32,
        ) -> *const c_void;
        // Private but exported; the same symbols m1ddc uses.
        fn IOAVServiceCreateWithService(alloc: *const c_void, service: Io) -> *mut c_void;
        fn IOAVServiceReadI2C(
            s: *mut c_void,
            chip: u32,
            offset: u32,
            buf: *mut u8,
            len: u32,
        ) -> i32;
        fn IOAVServiceWriteI2C(
            s: *mut c_void,
            chip: u32,
            offset: u32,
            buf: *const u8,
            len: u32,
        ) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(alloc: *const c_void, s: *const u8, enc: u32)
        -> *const c_void;
        fn CFStringGetCString(s: *const c_void, buf: *mut u8, len: isize, enc: u32) -> u8;
        fn CFGetTypeID(o: *const c_void) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFRelease(o: *const c_void);
    }

    const UTF8: u32 = 0x0800_0100;
    const CHIP: u32 = 0x37;
    const HOST: u32 = 0x51;

    pub struct Service {
        s: *mut c_void,
    }

    impl Drop for Service {
        fn drop(&mut self) {
            // SAFETY: created by IOAVServiceCreateWithService, a CF object released once.
            unsafe { CFRelease(self.s) }
        }
    }

    /// `[0]` source address, `[1]` 0x80 | length, the payload, then the checksum: the XOR of every byte before it
    /// and the host address 0x50 the reply is sent to.
    fn reply_checksum_ok(b: &[u8]) -> bool {
        let Some(len) = b.get(1).map(|l| usize::from(l & 0x7F)) else {
            return false;
        };
        b.len() > 2 + len && b[..2 + len].iter().fold(0x50u8, |a, x| a ^ x) == b[2 + len]
    }

    /// A string property of a registry entry, if it has one.
    fn string_property(entry: Io, key: &str) -> Option<String> {
        let k = format!("{key}\0");
        // SAFETY: NUL-terminated key; every CF object created here is released; the copy buffer is 128 bytes.
        unsafe {
            let cf = CFStringCreateWithCString(std::ptr::null(), k.as_ptr(), UTF8);
            if cf.is_null() {
                return None;
            }
            let v = IORegistryEntryCreateCFProperty(entry, cf, std::ptr::null(), 0);
            CFRelease(cf);
            if v.is_null() {
                return None;
            }
            let mut out = None;
            if CFGetTypeID(v) == CFStringGetTypeID() {
                let mut buf = [0u8; 128];
                if CFStringGetCString(v, buf.as_mut_ptr(), 128, UTF8) != 0 {
                    let n = buf.iter().position(|&b| b == 0).unwrap_or(0);
                    out = Some(String::from_utf8_lossy(&buf[..n]).into_owned());
                }
            }
            CFRelease(v);
            out
        }
    }

    impl Service {
        /// The DDC service of the one external display. With several external displays the registry does not say
        /// which service is which without more work, so the program refuses and the screen is set up by hand.
        pub fn open_external() -> Result<Service> {
            let mut found: Vec<Io> = Vec::new();
            // SAFETY: matching dictionary is consumed by the call; the iterator and entries are released below.
            unsafe {
                let m = IOServiceMatching(c"DCPAVServiceProxy".as_ptr().cast());
                let mut it: Io = 0;
                if m.is_null() || IOServiceGetMatchingServices(0, m, &mut it) != 0 {
                    bail!("this Mac does not offer a way to change an external monitor's settings");
                }
                loop {
                    let e = IOIteratorNext(it);
                    if e == 0 {
                        break;
                    }
                    if string_property(e, "Location").as_deref() == Some("External") {
                        found.push(e);
                    } else {
                        IOObjectRelease(e);
                    }
                }
                IOObjectRelease(it);
            }
            let result = match found.as_slice() {
                [] => Err(anyhow::anyhow!(
                    "no external monitor offers DDC on this Mac"
                )),
                [one] => {
                    // SAFETY: `one` is a live registry entry.
                    let s = unsafe { IOAVServiceCreateWithService(std::ptr::null(), *one) };
                    if s.is_null() {
                        Err(anyhow::anyhow!(
                            "macOS would not open the monitor's DDC link"
                        ))
                    } else {
                        Ok(Service { s })
                    }
                }
                _ => Err(anyhow::anyhow!(
                    "more than one external monitor: the program cannot tell which is which, so set them up by hand"
                )),
            };
            for e in found {
                // SAFETY: each entry came from IOIteratorNext and is released once.
                unsafe { IOObjectRelease(e) };
            }
            result
        }

        /// Send one DDC/CI message (`payload` is the bytes after the length byte) and read `reply_len` bytes.
        fn exchange(&mut self, payload: &[u8], reply_len: usize) -> Result<Vec<u8>> {
            let mut msg = vec![0x80 | payload.len() as u8];
            msg.extend_from_slice(payload);
            // The checksum covers the destination (0x6E) and source (0x51) bytes the bus adds.
            let chk = msg.iter().fold(0x6E ^ HOST as u8, |a, b| a ^ b);
            msg.push(chk);
            let mut last = String::new();
            for _ in 0..4 {
                // SAFETY: valid service; buffer lengths are passed.
                let w = unsafe {
                    IOAVServiceWriteI2C(self.s, CHIP, HOST, msg.as_ptr(), msg.len() as u32)
                };
                if w != 0 {
                    last = format!("write failed ({w:#x})");
                    sleep(Duration::from_millis(50));
                    continue;
                }
                if reply_len == 0 {
                    return Ok(Vec::new());
                }
                sleep(Duration::from_millis(60));
                let mut buf = vec![0u8; reply_len];
                // SAFETY: as above.
                let r = unsafe {
                    IOAVServiceReadI2C(self.s, CHIP, 0, buf.as_mut_ptr(), buf.len() as u32)
                };
                if r == 0 {
                    // A garbled read must not pass for an answer: the reply's XOR checksum (seeded with the
                    // host address 0x50) has to match.
                    if reply_checksum_ok(&buf) {
                        return Ok(buf);
                    }
                    last = "the reply's checksum was wrong".to_string();
                } else {
                    last = format!("read failed ({r:#x})");
                }
                sleep(Duration::from_millis(50));
            }
            bail!("the monitor did not answer over DDC ({last})")
        }

        pub fn read(&mut self, code: u8) -> Result<Vcp> {
            let r = self.exchange(&[0x01, code], 12)?;
            // [0]=0x6E [1]=length [2]=0x02 [3]=result [4]=code [5]=type [6..8]=max [8..10]=current
            if r.len() < 10 || r[2] != 0x02 || r[3] != 0 || r[4] != code {
                bail!("the monitor did not answer for code 0x{code:02X}");
            }
            Ok(Vcp {
                max: u32::from(r[6]) << 8 | u32::from(r[7]),
                cur: u32::from(r[8]) << 8 | u32::from(r[9]),
            })
        }

        pub fn set(&mut self, code: u8, value: u32) -> Result<()> {
            self.exchange(&[0x03, code, (value >> 8) as u8, value as u8], 0)?;
            Ok(())
        }

        /// "Save Current Settings" (MCCS command 0x0C, no data): the same framing as every other message, `0x81 0x0C`
        /// and the checksum `exchange` works out from the destination and source bytes. No reply is sent for it.
        pub fn save(&mut self) -> Result<()> {
            self.exchange(&[0x0C], 0)?;
            Ok(())
        }

        pub fn capabilities(&mut self) -> Result<String> {
            let mut out = Vec::new();
            let mut offset = 0u16;
            // A capability string comes in fragments of up to 32 bytes; an empty fragment ends it.
            for _ in 0..64 {
                let r = self.exchange(&[0xF3, (offset >> 8) as u8, offset as u8], 38)?;
                // The reply echoes the offset it answers; a fragment from another offset would garble the text.
                if r.len() < 5 || r[2] != 0xE3 || u16::from_be_bytes([r[3], r[4]]) != offset {
                    bail!("the monitor does not report capabilities");
                }
                let n = ((r[1] & 0x7F) as usize).saturating_sub(3).min(r.len() - 5);
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&r[5..5 + n]);
                offset += n as u16;
            }
            if out.is_empty() {
                bail!("the monitor does not report capabilities");
            }
            Ok(String::from_utf8_lossy(&out).into_owned())
        }
    }
}
