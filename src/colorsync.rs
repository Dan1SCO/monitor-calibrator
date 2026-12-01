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
}

/// The user's ColorSync profile folder.
pub fn profiles_dir() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").context("no home folder")?;
    Ok(PathBuf::from(home).join("Library/ColorSync/Profiles"))
}

/// Set (`Some(url)`) or clear (`None`) the display's custom profile.
fn set_custom(display_id: u32, profile: Option<&Path>) -> Result<()> {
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

/// Copy the profile into the user's folder and make it the display's profile. Returns the installed copy.
pub fn install(display_id: u32, profile: &Path) -> Result<PathBuf> {
    let dir = profiles_dir()?;
    fs::create_dir_all(&dir)?;
    let dest = dir.join(profile.file_name().context("profile has no file name")?);
    fs::copy(profile, &dest).with_context(|| format!("cannot copy into {}", dir.display()))?;
    set_custom(display_id, Some(&dest))?;
    Ok(dest)
}

/// Give the display its factory profile back and remove the copy this program installed.
pub fn uninstall(display_id: u32, installed: &Path) -> Result<()> {
    set_custom(display_id, None)?;
    if installed.starts_with(profiles_dir()?) {
        let _ = fs::remove_file(installed);
    }
    Ok(())
}
