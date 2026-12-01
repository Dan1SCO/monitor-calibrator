//! The colour profile a display uses for the current user, read before a run (so undo can put it back) and set again
//! on undo. Windows: the colour-management default of the display. macOS: the custom profile ColorSync holds for it.

use crate::display::Display;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// The user's own profile for this display, as a full path: None when it uses the system's or factory one.
pub fn current(d: &Display) -> Result<Option<PathBuf>> {
    #[cfg(windows)]
    return win::current(d);
    #[cfg(target_os = "macos")]
    return d
        .gdi_name
        .parse::<u32>()
        .map_or(Ok(None), crate::colorsync::current_custom);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = d;
        Ok(None)
    }
}

/// Make `profile` (one that is already installed) the user's profile for this display again.
pub fn set_current(d: &Display, profile: &Path) -> Result<()> {
    #[cfg(windows)]
    return win::set_current(d, profile);
    #[cfg(target_os = "macos")]
    return crate::colorsync::set_custom(d.gdi_name.parse()?, Some(profile));
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (d, profile);
        anyhow::bail!("not supported on this system")
    }
}

/// The folder Windows keeps installed profiles in.
#[cfg(windows)]
pub fn color_dir() -> Result<PathBuf> {
    win::color_dir()
}

#[cfg(windows)]
mod win {
    use super::Display;
    use anyhow::{Context, Result, bail};
    use std::path::{Path, PathBuf};
    use windows::{
        Win32::{
            Foundation::LUID,
            System::Com::CoTaskMemFree,
            UI::ColorSystem::{
                CPST_NONE, CPT_ICC, ColorProfileAddDisplayAssociation,
                ColorProfileGetDisplayDefault, GetColorDirectoryW,
                WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER,
            },
        },
        core::{PCWSTR, PWSTR},
    };

    fn luid(d: &Display) -> LUID {
        LUID {
            LowPart: d.win_adapter as u32,
            HighPart: (d.win_adapter >> 32) as i32,
        }
    }

    pub fn color_dir() -> Result<PathBuf> {
        let mut buf = vec![0u16; 520];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: the buffer holds `len` bytes.
        let ok =
            unsafe { GetColorDirectoryW(PCWSTR::null(), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
        if !ok.as_bool() {
            bail!("Windows would not say where its colour profiles are kept");
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }

    pub fn current(d: &Display) -> Result<Option<PathBuf>> {
        // SAFETY: the returned string is freed once with CoTaskMemFree.
        let name = unsafe {
            ColorProfileGetDisplayDefault(
                WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER,
                luid(d),
                d.win_source,
                CPT_ICC,
                CPST_NONE,
            )
        };
        let Ok(name) = name else { return Ok(None) };
        // SAFETY: a NUL-terminated string from the system, read before it is freed.
        let text = unsafe {
            let t = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0.cast_const().cast()));
            t
        };
        if text.is_empty() {
            return Ok(None);
        }
        let p = PathBuf::from(&text);
        Ok(Some(if p.is_absolute() {
            p
        } else {
            color_dir()?.join(p)
        }))
    }

    pub fn set_current(d: &Display, profile: &Path) -> Result<()> {
        let name: Vec<u16> = profile
            .file_name()
            .context("profile has no file name")?
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: `name` is NUL-terminated and outlives the call.
        unsafe {
            ColorProfileAddDisplayAssociation(
                WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER,
                PCWSTR(name.as_ptr()),
                luid(d),
                d.win_source,
                true,
                false,
            )
        }
        .context("Windows would not switch the display back to its earlier profile")
    }
}
