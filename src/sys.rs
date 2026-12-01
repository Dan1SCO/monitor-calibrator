//! Small system helpers: keep the screens awake, open a page or a settings pane, set a refresh rate, make a sound.
//! None of them asks for an administrator.

use anyhow::{Result, bail};
use std::{path::Path, process::Command};

/// The name of a colour tool that is running now and may hold the colorimeter (only one program can). Jobs run one at a
/// time, so any such process at the start of a measurement belongs to someone else.
pub fn meter_in_use() -> Option<String> {
    const TOOLS: [&str; 4] = ["dispread", "dispcal", "spotread", "chartread"];
    process_names()
        .into_iter()
        .find(|n| TOOLS.contains(&program_stem(n)))
}

/// Every running process's image name or path, lower case, from the system's own process list.
fn process_names() -> Vec<String> {
    #[cfg(windows)]
    let out = hidden(Command::new("tasklist").args(["/FO", "CSV", "/NH"])).output();
    #[cfg(not(windows))]
    let out = Command::new("ps").args(["-A", "-o", "comm="]).output();
    let Ok(out) = out else {
        return Vec::new();
    };
    // tasklist's CSV starts each line with the quoted image name; ps prints the bare path.
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches('"')
                .split('"')
                .next()
                .unwrap_or("")
                .to_lowercase()
        })
        .collect()
}

/// A process name or path without its folder and ".exe".
fn program_stem(name: &str) -> &str {
    name.rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim_end_matches(".exe")
}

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

/// Tie a child process to this program: when the program ends for any reason, Windows ends the child too (a job
/// object with kill-on-close). Other systems already end children with their program or leave that to the caller.
pub fn tie_to_this_program(child: &std::process::Child) {
    #[cfg(windows)]
    {
        use std::{ffi::c_void, os::windows::io::AsRawHandle, sync::OnceLock};
        use windows::{
            Win32::{
                Foundation::HANDLE,
                System::JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                    SetInformationJobObject,
                },
            },
            core::PCWSTR,
        };
        // The job handle lives as long as the program: closing it (at exit) is what kills the children.
        static JOB: OnceLock<Option<isize>> = OnceLock::new();
        let job = JOB.get_or_init(|| {
            // SAFETY: plain calls; the structure is fully initialised and its size is passed.
            unsafe {
                let h = CreateJobObjectW(None, PCWSTR::null()).ok()?;
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast::<c_void>(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
                .ok()?;
                Some(h.0 as isize)
            }
        });
        if let Some(h) = job {
            // SAFETY: both handles are live; a child already in another job is left as it is.
            let _ = unsafe {
                AssignProcessToJobObject(HANDLE(*h as *mut c_void), HANDLE(child.as_raw_handle()))
            };
        }
    }
    #[cfg(not(windows))]
    let _ = child;
}

/// Whether a process with this id is still running.
pub fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{CloseHandle, STILL_ACTIVE},
            System::Threading::{
                GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        };
        // SAFETY: plain calls; the handle is closed before returning.
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut code = 0u32;
            let alive = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
            let _ = CloseHandle(h);
            alive
        }
    }
    #[cfg(not(windows))]
    {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        // SAFETY: signal 0 only checks that the process exists.
        unsafe { kill(pid as i32, 0) == 0 }
    }
}

/// Which of these program names (without ".exe") are running now, from the system's own process list.
pub fn running(names: &[String]) -> Vec<String> {
    let list = process_names();
    let stems: Vec<&str> = list.iter().map(|n| program_stem(n)).collect();
    names
        .iter()
        .filter(|n| stems.contains(&n.to_lowercase().as_str()))
        .cloned()
        .collect()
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
    #[cfg(target_os = "linux")]
    Command::new("xdg-open").arg(target).spawn()?;
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    bail!("cannot open {target} on this system");
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    Ok(())
}

/// Which settings pane to open.
#[derive(Debug, Clone, Copy)]
pub enum Settings {
    Displays,
    NightLight,
}

pub fn open_settings(which: Settings) -> Result<()> {
    // Through the shell itself: `cmd /c start` with no console did not open a settings page on a Windows 11 PC.
    #[cfg(windows)]
    {
        let page = match which {
            Settings::Displays => "ms-settings:display",
            Settings::NightLight => "ms-settings:nightlight",
        };
        Command::new("explorer.exe").arg(page).spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    return open_target(match which {
        Settings::Displays | Settings::NightLight => {
            "x-apple.systempreferences:com.apple.Displays-Settings.extension"
        }
    });
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = which;
        bail!("no settings pane on this system")
    }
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
        let quote = |s: &str| s.replace('\'', "''");
        // -PassThru and the exit code carry the elevated program's own result back (a failed step is a failure here).
        let script = format!(
            "$p = Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            quote(&exe.display().to_string()),
            quote(args)
        );
        let st = hidden(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
            .status()?;
        if !st.success() {
            bail!("the step was not allowed, or it did not work");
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
