//! The computer-side part of a measuring run: other programs' windows moved off the measured screen and put back,
//! and the pointer kept off it. What was moved is written to `stage.json` in the run folder before anything moves, so
//! a crash leaves a list to put back at the next start. Windows only; on macOS these are guided (see `howto.toml`).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// A screen rectangle in desktop pixels: left, top, right, bottom.
pub type Rect = [i32; 4];

/// One window moved off the measured screen: its handle, its process (so a reused handle is never moved back), and the
/// placement it had.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Moved {
    pub hwnd: isize,
    pub pid: u32,
    /// `WINDOWPLACEMENT`'s normal rectangle and show state, as it was.
    pub normal: Rect,
    pub show: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct StageFile {
    pub moved: Vec<Moved>,
    /// The pointer was confined to this rectangle (released at the end, at Stop and at every start).
    pub clip: Option<Rect>,
}

const FILE: &str = "stage.json";

impl StageFile {
    pub fn save(&self, run_dir: &Path) -> Result<()> {
        fs::create_dir_all(run_dir)?;
        fs::write(run_dir.join(FILE), serde_json::to_vec_pretty(self)?)
            .with_context(|| format!("cannot write {}", run_dir.join(FILE).display()))
    }

    pub fn load(run_dir: &Path) -> Option<StageFile> {
        serde_json::from_slice(&fs::read(run_dir.join(FILE)).ok()?).ok()
    }

    /// Mark the stage as put back (the file stays, as the run's record).
    pub fn finish(run_dir: &Path) {
        let _ = fs::rename(run_dir.join(FILE), run_dir.join("stage.done.json"));
    }
}

/// What sits on a point of the desktop and what has the front, as program names (lower case, no ".exe"), for the
/// check that nothing else came over the patch during a reading. None where it cannot be told.
pub fn front_and_at(x: i32, y: i32) -> Option<(String, String)> {
    #[cfg(windows)]
    {
        use windows::{
            Win32::{
                Foundation::{CloseHandle, HWND, POINT},
                System::Threading::{
                    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                    QueryFullProcessImageNameW,
                },
                UI::WindowsAndMessaging::{
                    GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint,
                },
            },
            core::PWSTR,
        };
        let name = |h: HWND| -> String {
            let mut pid = 0u32;
            // SAFETY: plain queries; the process handle is closed.
            unsafe {
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid == std::process::id() {
                    return "self".into();
                }
                let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                    return String::new();
                };
                let mut buf = [0u16; 512];
                let mut len = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    p,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok();
                let _ = CloseHandle(p);
                if !ok {
                    return String::new();
                }
                let full = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
                full.rsplit('\\')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(".exe")
                    .to_string()
            }
        };
        // SAFETY: plain queries.
        let (front, at) = unsafe { (GetForegroundWindow(), WindowFromPoint(POINT { x, y })) };
        Some((name(front), name(at)))
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        None
    }
}

/// Keep the pointer inside `r` (the screen the kit's window is on). Released by [`release_pointer`].
pub fn confine_pointer(r: Rect) {
    #[cfg(windows)]
    {
        use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::ClipCursor};
        let rc = RECT {
            left: r[0],
            top: r[1],
            right: r[2],
            bottom: r[3],
        };
        // SAFETY: plain call with a valid rectangle.
        let _ = unsafe { ClipCursor(Some(&rc)) };
    }
    #[cfg(not(windows))]
    let _ = r;
}

/// Free the pointer. Safe to call at any time, also when nothing was confined.
pub fn release_pointer() {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::ClipCursor;
        // SAFETY: plain call; no rectangle frees the pointer.
        let _ = unsafe { ClipCursor(None) };
    }
}

/// The visible top-level windows of other programs whose centre is on `screen`, skipping the desktop and taskbar, this
/// program, and the measuring programs (`skip`, without ".exe").
#[cfg(windows)]
fn windows_on(screen: Rect, skip: &[String]) -> Vec<(isize, u32, Rect, u32)> {
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, LPARAM, RECT},
            System::Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
            UI::WindowsAndMessaging::*,
        },
        core::{BOOL, PWSTR},
    };
    let mut all: Vec<isize> = Vec::new();
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the address of the Vec passed below, alive for the whole enumeration.
        let v = unsafe { &mut *(l.0 as *mut Vec<isize>) };
        v.push(h.0 as isize);
        BOOL(1)
    }
    // SAFETY: the callback only pushes into the Vec whose address is passed.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    let me = std::process::id();
    let mut out = Vec::new();
    for h in all {
        let hwnd = HWND(h as *mut _);
        // SAFETY: plain queries on a window handle; a handle that died meanwhile just fails them.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                continue;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(hwnd, &mut class) as usize;
            let class = String::from_utf16_lossy(&class[..n]);
            if [
                "Shell_TrayWnd",
                "Shell_SecondaryTrayWnd",
                "Progman",
                "WorkerW",
            ]
            .contains(&class.as_str())
            {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == me || pid == 0 {
                continue;
            }
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 512];
                let mut len = buf.len() as u32;
                let name = if QueryFullProcessImageNameW(
                    p,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                {
                    String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
                } else {
                    String::new()
                };
                let _ = CloseHandle(p);
                let base = name
                    .rsplit('\\')
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(".exe")
                    .to_string();
                if skip.iter().any(|s| s.to_lowercase() == base) {
                    continue;
                }
            }
            let mut wp = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(hwnd, &mut wp).is_err() {
                continue;
            }
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() {
                continue;
            }
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            if cx < screen[0] || cx >= screen[2] || cy < screen[1] || cy >= screen[3] {
                continue;
            }
            let n = wp.rcNormalPosition;
            out.push((h, pid, [n.left, n.top, n.right, n.bottom], wp.showCmd));
        }
    }
    out
}

/// Move other programs' windows from `from` to `to` (each screen in desktop pixels), keeping their size where it fits.
/// The list is saved to the run folder first; returns it for the put-back.
pub fn move_windows(
    run_dir: &Path,
    from: Rect,
    to: Rect,
    skip: &[String],
    file: &mut StageFile,
) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{HWND, RECT},
            UI::WindowsAndMessaging::*,
        };
        let found = windows_on(from, skip);
        file.moved = found
            .iter()
            .map(|(h, pid, normal, show)| Moved {
                hwnd: *h,
                pid: *pid,
                normal: *normal,
                show: *show,
            })
            .collect();
        file.save(run_dir)?;
        for m in &file.moved {
            let (w, h) = (m.normal[2] - m.normal[0], m.normal[3] - m.normal[1]);
            let (w, h) = (w.min(to[2] - to[0]), h.min(to[3] - to[1]));
            let left = to[0] + ((to[2] - to[0]) - w) / 2;
            let top = to[1] + ((to[3] - to[1]) - h) / 2;
            let wp = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: m.show,
                rcNormalPosition: RECT {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                },
                ..Default::default()
            };
            // SAFETY: a placement for a window found a moment ago; a window that closed meanwhile just fails it.
            let _ = unsafe { SetWindowPlacement(HWND(m.hwnd as *mut _), &wp) };
        }
    }
    #[cfg(not(windows))]
    let _ = (run_dir, from, to, skip, file);
    Ok(())
}

/// Put every moved window back where it was, if it is still the same program's window.
pub fn put_back(file: &StageFile) {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{HWND, RECT},
            UI::WindowsAndMessaging::*,
        };
        for m in &file.moved {
            let hwnd = HWND(m.hwnd as *mut _);
            let mut pid = 0u32;
            // SAFETY: plain queries and a placement on a handle checked to belong to the same process.
            unsafe {
                if !IsWindow(Some(hwnd)).as_bool() {
                    continue;
                }
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != m.pid {
                    continue;
                }
                let wp = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    showCmd: m.show,
                    rcNormalPosition: RECT {
                        left: m.normal[0],
                        top: m.normal[1],
                        right: m.normal[2],
                        bottom: m.normal[3],
                    },
                    ..Default::default()
                };
                let _ = SetWindowPlacement(hwnd, &wp);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = file;
    release_pointer();
}
