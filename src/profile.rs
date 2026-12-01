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

/// Give a finished profile its full title (with characters the colour tools' command line cannot carry, such as the
/// middle dot of `MSI X50 · Dark room · 1 Dec 2026`). The title is written as the profile's description: for a
/// version 2 profile the Unicode part of the `desc` tag (the plain part keeps `-`), for version 4 an `mluc` tag. The
/// new tag is appended to the file and the tag table points at it; the profile's checksum field is cleared (the
/// standard's "not calculated").
pub fn set_description(path: &Path, title: &str) -> Result<()> {
    use anyhow::{Context, bail};
    let mut b = std::fs::read(path)?;
    if b.len() < 132 || &b[36..40] != b"acsp" {
        bail!("{} is not a colour profile", path.display());
    }
    let count = u32::from_be_bytes(b[128..132].try_into()?) as usize;
    let entry = (0..count)
        .map(|i| 132 + 12 * i)
        .find(|e| b.get(*e..*e + 4) == Some(b"desc".as_slice()))
        .context("the profile has no description tag")?;
    let off = u32::from_be_bytes(b[entry + 4..entry + 8].try_into()?) as usize;
    let kind: [u8; 4] = b
        .get(off..off + 4)
        .context("the description tag points outside the file")?
        .try_into()?;
    let utf16: Vec<u8> = title.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut tag: Vec<u8> = Vec::new();
    match &kind {
        b"desc" => {
            let ascii: String = title
                .chars()
                .map(|c| if c.is_ascii() { c } else { '-' })
                .collect();
            tag.extend(b"desc\0\0\0\0");
            tag.extend(((ascii.len() + 1) as u32).to_be_bytes());
            tag.extend(ascii.as_bytes());
            tag.push(0);
            tag.extend(0u32.to_be_bytes());
            tag.extend(((utf16.len() / 2 + 1) as u32).to_be_bytes());
            tag.extend(&utf16);
            tag.extend([0, 0]);
            // Macintosh script description: empty (code 0, count 0, 67 bytes).
            tag.extend([0u8; 2 + 1 + 67]);
        }
        b"mluc" => {
            tag.extend(b"mluc\0\0\0\0");
            tag.extend(1u32.to_be_bytes());
            tag.extend(12u32.to_be_bytes());
            tag.extend(b"enUS");
            tag.extend((utf16.len() as u32).to_be_bytes());
            tag.extend(28u32.to_be_bytes());
            tag.extend(&utf16);
        }
        other => bail!("an unknown description tag type {other:?}"),
    }
    while b.len() % 4 != 0 {
        b.push(0);
    }
    let at = b.len() as u32;
    b.extend(&tag);
    while b.len() % 4 != 0 {
        b.push(0);
    }
    b[entry + 4..entry + 8].copy_from_slice(&at.to_be_bytes());
    b[entry + 8..entry + 12].copy_from_slice(&(tag.len() as u32).to_be_bytes());
    let len = b.len() as u32;
    b[0..4].copy_from_slice(&len.to_be_bytes());
    b[84..100].fill(0);
    std::fs::write(path, b)?;
    Ok(())
}

/// The profile the display uses while HDR is on. Windows only: a Mac has no separate HDR profile.
pub fn current_hdr(d: &Display) -> Result<Option<PathBuf>> {
    #[cfg(windows)]
    return win::current_hdr(d);
    #[cfg(not(windows))]
    {
        let _ = d;
        Ok(None)
    }
}

/// Install a profile file for the current user and make it the display's HDR profile (Windows).
pub fn install_hdr(d: &Display, source: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let installed = win::install_file(source)?;
        win::set_hdr(d, &installed)?;
        Ok(installed)
    }
    #[cfg(not(windows))]
    {
        let _ = (d, source);
        anyhow::bail!("an HDR profile is a Windows feature")
    }
}

/// Put the display's HDR profile back: the earlier one when there was one, else none of its own.
pub fn restore_hdr(d: &Display, installed: &Path, previous: Option<&Path>) -> Result<()> {
    #[cfg(windows)]
    {
        match previous {
            Some(p) => win::set_hdr(d, p),
            None => win::clear_hdr(d, installed),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (d, installed, previous);
        anyhow::bail!("an HDR profile is a Windows feature")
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
                CPST_EXTENDED_DISPLAY_COLOR_MODE, CPST_NONE, CPT_ICC,
                ColorProfileAddDisplayAssociation, ColorProfileGetDisplayDefault,
                ColorProfileRemoveDisplayAssociation, GetColorDirectoryW, InstallColorProfileW,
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
        default_of(d, CPST_NONE)
    }

    /// The profile the display uses while HDR is on (the "extended" list, which Windows keeps apart from the SDR one).
    pub fn current_hdr(d: &Display) -> Result<Option<PathBuf>> {
        default_of(d, CPST_EXTENDED_DISPLAY_COLOR_MODE)
    }

    /// Copy a profile file into the system's colour folder (for the current user's use) and return the installed path.
    pub fn install_file(source: &Path) -> Result<PathBuf> {
        let wide: Vec<u16> = source
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call.
        let ok = unsafe { InstallColorProfileW(PCWSTR::null(), PCWSTR(wide.as_ptr())) };
        if !ok.as_bool() {
            bail!("Windows would not install the profile");
        }
        Ok(color_dir()?.join(source.file_name().context("profile has no file name")?))
    }

    /// Make an installed profile the display's HDR profile for the current user. The SDR list is not touched.
    pub fn set_hdr(d: &Display, installed: &Path) -> Result<()> {
        let name: Vec<u16> = installed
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
                true,
            )
        }
        .context("Windows would not make that the screen's HDR profile")
    }

    /// Take an installed profile off the display's HDR list (the file stays where it is).
    pub fn clear_hdr(d: &Display, installed: &Path) -> Result<()> {
        let name: Vec<u16> = installed
            .file_name()
            .context("profile has no file name")?
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: `name` is NUL-terminated and outlives the call.
        unsafe {
            ColorProfileRemoveDisplayAssociation(
                WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER,
                PCWSTR(name.as_ptr()),
                luid(d),
                d.win_source,
                true,
            )
        }
        .context("Windows would not take that profile off the screen's HDR list")
    }

    fn default_of(
        d: &Display,
        subtype: windows::Win32::UI::ColorSystem::COLORPROFILESUBTYPE,
    ) -> Result<Option<PathBuf>> {
        // SAFETY: the returned string is freed once with CoTaskMemFree.
        let name = unsafe {
            ColorProfileGetDisplayDefault(
                WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER,
                luid(d),
                d.win_source,
                CPT_ICC,
                subtype,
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
