//! Small system helpers: keep the screens awake, open a page or a settings pane, set a refresh rate, make a sound.
//! None of them asks for an administrator.

use anyhow::{Result, bail};
use std::{path::Path, process::Command};

/// Keeps the computer and its screens awake while it lives. Nothing is changed that outlives the program.
pub struct Awake {
    #[cfg(target_os = "macos")]
    child: Option<std::process::Child>,
}

impl Awake {
    pub fn new() -> Awake {
        #[cfg(windows)]
        {
            use windows::Win32::System::Power::{
                ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
            };
            // SAFETY: plain call; the state lasts until the thread ends or the program resets it.
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
            };
            Awake {}
        }
        #[cfg(target_os = "macos")]
        {
            // caffeinate holds the assertion for as long as this program's process exists.
            let child = Command::new("caffeinate")
                .args(["-d", "-i", "-w", &std::process::id().to_string()])
                .spawn()
                .ok();
            Awake { child }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        Awake {}
    }
}

impl Default for Awake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows::Win32::System::Power::{ES_CONTINUOUS, SetThreadExecutionState};
            // SAFETY: plain call that clears the request made in `new`.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        }
        #[cfg(target_os = "macos")]
        if let Some(c) = &mut self.child {
            let _ = c.kill();
        }
    }
}

/// No console window for a helper process.
#[cfg(windows)]
fn hidden(cmd: &mut Command) -> &mut Command {
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000);
    cmd
}

/// Open a file or page with the system's default program.
pub fn open_path(path: &Path) -> Result<()> {
    open_target(&path.display().to_string())
}

fn open_target(target: &str) -> Result<()> {
    #[cfg(windows)]
    hidden(Command::new("cmd").args(["/c", "start", "", target])).spawn()?;
    #[cfg(target_os = "macos")]
    Command::new("open").arg(target).spawn()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    bail!("cannot open {target} on this system");
    #[cfg(any(windows, target_os = "macos"))]
    Ok(())
}

/// Which settings pane to open.
#[derive(Debug, Clone, Copy)]
pub enum Settings {
    Displays,
    NightLight,
}

pub fn open_settings(which: Settings) -> Result<()> {
    #[cfg(windows)]
    return open_target(match which {
        Settings::Displays => "ms-settings:display",
        Settings::NightLight => "ms-settings:nightlight",
    });
    #[cfg(target_os = "macos")]
    return open_target(match which {
        Settings::Displays | Settings::NightLight => {
            "x-apple.systempreferences:com.apple.Displays-Settings.extension"
        }
    });
    #[cfg(not(any(windows, target_os = "macos")))]
    bail!("no settings pane on this system")
}

/// Windows: set one display to a refresh rate it lists, for this session only (nothing is saved).
pub fn set_refresh(gdi_name: &str, hz: u32) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::{
            Win32::Graphics::Gdi::{
                CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
                DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
            },
            core::PCWSTR,
        };
        let dev: Vec<u16> = gdi_name.encode_utf16().chain(Some(0)).collect();
        let mut dm = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: `dm` has dmSize set and `dev` is NUL-terminated; the same structure goes back unchanged but for
        // the frequency.
        unsafe {
            if !EnumDisplaySettingsW(PCWSTR(dev.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm).as_bool()
            {
                bail!("cannot read the display's current mode");
            }
            dm.dmDisplayFrequency = hz;
            dm.dmFields |= DM_DISPLAYFREQUENCY;
            let rc =
                ChangeDisplaySettingsExW(PCWSTR(dev.as_ptr()), Some(&dm), None, CDS_TYPE(0), None);
            if rc != DISP_CHANGE_SUCCESSFUL {
                bail!("Windows would not switch to {hz} Hz");
            }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (gdi_name, hz);
        bail!("use the Displays settings to change the refresh rate")
    }
}

/// Run this program again with the administrator prompt, for one command that needs it. Only ever called from a
/// button that says so.
pub fn run_elevated(args: &str) -> Result<()> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe()?;
        let script = format!(
            "Start-Process -FilePath '{}' -ArgumentList '{args}' -Verb RunAs -Wait",
            exe.display().to_string().replace('\'', "''")
        );
        let st = hidden(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
            .status()?;
        if !st.success() {
            bail!("the permission was not given");
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        bail!("this step is not needed on this system")
    }
}

/// A short system sound, for when a long step finishes.
pub fn chime() {
    #[cfg(windows)]
    {
        use windows::Win32::{
            System::Diagnostics::Debug::MessageBeep, UI::WindowsAndMessaging::MB_OK,
        };
        // SAFETY: plain call.
        let _ = unsafe { MessageBeep(MB_OK) };
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("afplay")
        .arg("/System/Library/Sounds/Glass.aiff")
        .spawn();
}
