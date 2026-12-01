//! macOS profile install through ColorSync, for the current user and with no password.
//!
//! The profile is copied into `~/Library/ColorSync/Profiles` and set as the display's custom profile with
//! `ColorSyncDeviceSetCustomProfiles`, so macOS itself loads the profile's calibration curve (`vcgt`).

use anyhow::{Context, Result, bail};
use std::{
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(id: u32) -> *const c_void;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kColorSyncDisplayDeviceClass: *const c_void;
    static kColorSyncDeviceDefaultProfileID: *const c_void;
    static kColorSyncCustomProfiles: *const c_void;
    fn ColorSyncDeviceCopyDeviceInfo(class: *const c_void, device: *const c_void) -> *const c_void;
    fn ColorSyncDeviceSetCustomProfiles(
        class: *const c_void,
        device: *const c_void,
        info: *const c_void,
    ) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFNull: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    fn CFURLCreateFromFileSystemRepresentation(
        alloc: *const c_void,
        buf: *const u8,
        len: isize,
        is_dir: u8,
    ) -> *const c_void;
    fn CFDictionaryCreate(
        alloc: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        n: isize,
        key_cb: *const c_void,
        value_cb: *const c_void,
    ) -> *const c_void;
    fn CFRelease(o: *const c_void);
    fn CFDictionaryGetValue(d: *const c_void, key: *const c_void) -> *const c_void;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFGetTypeID(o: *const c_void) -> usize;
    fn CFURLGetTypeID() -> usize;
    fn CFURLGetFileSystemRepresentation(
        url: *const c_void,
        resolve: u8,
        buf: *mut u8,
        max: isize,
    ) -> u8;
}

/// The user's ColorSync profile folder.
pub fn profiles_dir() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").context("no home folder")?;
    Ok(PathBuf::from(home).join("Library/ColorSync/Profiles"))
}

/// The display's custom profile (the one the user or a calibration set), if it has one; None when it uses the
/// factory profile.
pub fn current_custom(display_id: u32) -> Result<Option<PathBuf>> {
    // SAFETY: every CF object created or copied here is released; values read from the dictionaries are only used
    // while their owner is alive.
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(display_id);
        if uuid.is_null() {
            bail!("macOS does not know display {display_id}");
        }
        let info = ColorSyncDeviceCopyDeviceInfo(kColorSyncDisplayDeviceClass, uuid);
        CFRelease(uuid);
        if info.is_null() {
            return Ok(None);
        }
        let mut found = None;
        let custom = CFDictionaryGetValue(info, kColorSyncCustomProfiles);
        if !custom.is_null() && CFGetTypeID(custom) == CFDictionaryGetTypeID() {
            let url = CFDictionaryGetValue(custom, kColorSyncDeviceDefaultProfileID);
            if !url.is_null() && CFGetTypeID(url) == CFURLGetTypeID() {
                let mut buf = [0u8; 1024];
                if CFURLGetFileSystemRepresentation(url, 1, buf.as_mut_ptr(), 1024) != 0 {
                    let n = buf.iter().position(|&b| b == 0).unwrap_or(0);
                    found = Some(PathBuf::from(
                        String::from_utf8_lossy(&buf[..n]).into_owned(),
                    ));
                }
            }
        }
        CFRelease(info);
        Ok(found)
    }
}

/// Set (`Some`) or clear (`None`) the display's custom profile.
pub fn set_custom(display_id: u32, profile: Option<&Path>) -> Result<()> {
    // SAFETY: every CF object created here is released; the statics are the framework's own constants.
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(display_id);
        if uuid.is_null() {
            bail!("macOS does not know display {display_id}");
        }
        let url = match profile {
            Some(p) => {
                let b = p.to_string_lossy();
                let u = CFURLCreateFromFileSystemRepresentation(
                    std::ptr::null(),
                    b.as_ptr(),
                    b.len() as isize,
                    0,
                );
                if u.is_null() {
                    CFRelease(uuid);
                    bail!("cannot make a URL for {}", p.display());
                }
                Some(u)
            }
            None => None,
        };
        let keys = [kColorSyncDeviceDefaultProfileID];
        let values = [url.unwrap_or(kCFNull)];
        let info = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        );
        let ok = !info.is_null()
            && ColorSyncDeviceSetCustomProfiles(kColorSyncDisplayDeviceClass, uuid, info);
        if !info.is_null() {
            CFRelease(info);
        }
        if let Some(u) = url {
            CFRelease(u);
        }
        CFRelease(uuid);
        if ok {
            Ok(())
        } else {
            bail!("ColorSync would not set the profile for display {display_id}")
        }
    }
}

/// Copy the profile into the user's folder and make it the display's profile. Returns the installed copy. A file
/// already there under that name (the person's own, or another display's) is never overwritten.
pub fn install(display_id: u32, profile: &Path) -> Result<PathBuf> {
    let dir = profiles_dir()?;
    fs::create_dir_all(&dir)?;
    let dest = dir.join(profile.file_name().context("profile has no file name")?);
    if dest.exists() {
        bail!("{} already exists; it was left alone", dest.display());
    }
    fs::copy(profile, &dest).with_context(|| format!("cannot copy into {}", dir.display()))?;
    set_custom(display_id, Some(&dest))?;
    Ok(dest)
}

/// Put the display's earlier custom profile back (the factory profile when it had none) and remove the copy this
/// program installed.
pub fn uninstall(display_id: u32, installed: &Path, previous: Option<&Path>) -> Result<()> {
    set_custom(display_id, previous.filter(|p| p.is_file()))?;
    if installed.starts_with(profiles_dir()?) {
        let _ = fs::remove_file(installed);
    }
    Ok(())
}
