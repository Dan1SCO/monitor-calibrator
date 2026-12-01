//! A plain cover over one screen during a measuring run: one grey, a hole where the patch is drawn, and during line-up
//! the white box with one line of words. Windows: a GDI window on its own thread, topmost, never activated, so the
//! graphics driver's game overlays never take it for a game; it asks to stay on top every second (covering the
//! taskbar after another window was clicked), and the hole is cut out of the window itself, so the colour tool's patch
//! shows through whichever window is above. Elsewhere `open` fails and the caller draws its own cover.

use anyhow::Result;

/// What the cover shows, in the screen's own pixels from its top-left corner.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// The surround's grey, 0 to 255.
    pub grey: u8,
    /// Left, top, right, bottom of the hole the patch shows through.
    pub hole: Option<[i32; 4]>,
    /// The line-up box and its grey.
    pub lit_box: Option<([i32; 4], u8)>,
    /// One line of words: text, centre x, top y, grey.
    pub line: Option<(String, i32, i32, u8)>,
    /// The progress track: left, top, right, bottom, track grey, marker left, marker right, marker grey.
    pub track: Option<([i32; 4], u8, i32, i32, u8)>,
}

pub struct Cover {
    inner: imp::Window,
}

impl Cover {
    /// Open over the screen at left, top, width, height (desktop pixels).
    pub fn open(rect: (i32, i32, u32, u32), scene: Scene) -> Result<Cover> {
        Ok(Cover {
            inner: imp::Window::open(rect, scene)?,
        })
    }

    pub fn set(&self, scene: Scene) {
        self.inner.set(scene);
    }

    /// A click on the cover: on a single screen it is the only way to reach Stop.
    pub fn clicked(&self) -> bool {
        self.inner.clicked()
    }
}

#[cfg(windows)]
mod imp {
    use super::Scene;
    use anyhow::{Result, bail};
    use std::{
        cell::RefCell,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::{Receiver, RecvTimeoutError, Sender, channel},
        },
        thread::JoinHandle,
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::Gdi::{
                BeginPaint, CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, EndPaint,
                FillRect, InvalidateRect, PAINTSTRUCT, RGN_DIFF, SetBkMode, SetTextAlign,
                SetTextColor, SetWindowRgn, TA_CENTER, TRANSPARENT, TextOutW,
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_TOPMOST,
                MSG, PM_REMOVE, PeekMessageW, RegisterClassExW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage, WNDCLASSEXW,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
        core::{PCWSTR, w},
    };

    enum Cmd {
        Set(Scene),
        Close,
    }

    pub struct Window {
        tx: Sender<Cmd>,
        join: Option<JoinHandle<()>>,
        clicked: Arc<AtomicBool>,
    }

    thread_local! {
        static SCENE: RefCell<Scene> = RefCell::new(Scene::default());
        static CLICK: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    }

    impl Window {
        pub fn open(rect: (i32, i32, u32, u32), scene: Scene) -> Result<Window> {
            let (tx, rx) = channel::<Cmd>();
            let (ready_tx, ready_rx) = channel::<Result<(), String>>();
            let clicked = Arc::new(AtomicBool::new(false));
            let c = clicked.clone();
            let join = std::thread::spawn(move || {
                // SAFETY: the window is created, painted and destroyed on this one thread.
                if let Err(e) = unsafe { run(rect, scene, c, &rx, &ready_tx) } {
                    let _ = ready_tx.send(Err(format!("{e:#}")));
                }
            });
            match ready_rx.recv_timeout(Duration::from_secs(10)) {
                Ok(Ok(())) => Ok(Window {
                    tx,
                    join: Some(join),
                    clicked,
                }),
                Ok(Err(e)) => bail!("{e}"),
                Err(_) => bail!("the cover window did not open"),
            }
        }

        pub fn set(&self, scene: Scene) {
            let _ = self.tx.send(Cmd::Set(scene));
        }

        pub fn clicked(&self) -> bool {
            self.clicked.load(Ordering::Relaxed)
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            let _ = self.tx.send(Cmd::Close);
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    fn rgb(g: u8) -> COLORREF {
        COLORREF(u32::from(g) | u32::from(g) << 8 | u32::from(g) << 16)
    }

    fn rect(r: [i32; 4]) -> RECT {
        RECT {
            left: r[0],
            top: r[1],
            right: r[2],
            bottom: r[3],
        }
    }

    unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: GDI calls inside WM_PAINT on this window's own thread; every object made is deleted.
        unsafe {
            match m {
                // WM_PAINT
                0x000F => {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(h, &mut ps);
                    SCENE.with(|s| {
                        let s = s.borrow();
                        let fill = |r: RECT, g: u8| {
                            let b = CreateSolidBrush(rgb(g));
                            FillRect(dc, &r, b);
                            let _ = DeleteObject(b.into());
                        };
                        fill(ps.rcPaint, s.grey);
                        if let Some((r, g)) = s.lit_box {
                            fill(rect(r), g);
                        }
                        if let Some((r, tg, ml, mr, mg)) = s.track {
                            fill(rect(r), tg);
                            fill(rect([ml, r[1], mr, r[3]]), mg);
                        }
                        if let Some((text, x, y, g)) = &s.line {
                            SetBkMode(dc, TRANSPARENT);
                            SetTextColor(dc, rgb(*g));
                            SetTextAlign(dc, TA_CENTER);
                            let t: Vec<u16> = text.encode_utf16().collect();
                            let _ = TextOutW(dc, *x, *y, &t);
                        }
                    });
                    let _ = EndPaint(h, &ps);
                    LRESULT(0)
                }
                // WM_LBUTTONDOWN, WM_RBUTTONDOWN: a click means stop.
                0x0201 | 0x0204 => {
                    CLICK.with(|c| {
                        if let Some(c) = &*c.borrow() {
                            c.store(true, Ordering::Relaxed);
                        }
                    });
                    LRESULT(0)
                }
                // WM_MOUSEACTIVATE: never take the focus (MA_NOACTIVATE).
                0x0021 => LRESULT(3),
                _ => DefWindowProcW(h, m, wp, lp),
            }
        }
    }

    /// Cut the hole out of the window, so whatever is under it (the patch) shows.
    unsafe fn apply_region(hwnd: HWND, w: i32, h: i32, hole: Option<[i32; 4]>) {
        // SAFETY: regions made here; SetWindowRgn takes ownership of the one it is given.
        unsafe {
            let all = CreateRectRgn(0, 0, w, h);
            if let Some(r) = hole {
                let cut = CreateRectRgn(r[0], r[1], r[2], r[3]);
                CombineRgn(Some(all), Some(all), Some(cut), RGN_DIFF);
                let _ = DeleteObject(cut.into());
            }
            SetWindowRgn(hwnd, Some(all), true);
        }
    }

    unsafe fn run(
        r: (i32, i32, u32, u32),
        scene: Scene,
        clicked: Arc<AtomicBool>,
        rx: &Receiver<Cmd>,
        ready: &Sender<Result<(), String>>,
    ) -> Result<()> {
        // SAFETY: plain Win32 calls on this thread; the window is destroyed before the thread ends.
        unsafe {
            let hinst = GetModuleHandleW(None)?;
            let class = w!("MonitorCalibratorCover");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: class,
                ..Default::default()
            };
            // A second cover on another screen finds the class already there; that is fine.
            RegisterClassExW(&wc);
            CLICK.with(|c| *c.borrow_mut() = Some(clicked));
            let hole = scene.hole;
            SCENE.with(|s| *s.borrow_mut() = scene);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                PCWSTR::null(),
                WS_POPUP,
                r.0,
                r.1,
                r.2 as i32,
                r.3 as i32,
                None,
                None,
                Some(hinst.into()),
                None,
            )?;
            apply_region(hwnd, r.2 as i32, r.3 as i32, hole);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = ready.send(Ok(()));
            let mut last_top = Instant::now();
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(Cmd::Set(s)) => {
                        let changed_hole = SCENE.with(|cur| cur.borrow().hole != s.hole);
                        let hole = s.hole;
                        SCENE.with(|cur| *cur.borrow_mut() = s);
                        if changed_hole {
                            apply_region(hwnd, r.2 as i32, r.3 as i32, hole);
                        }
                        let _ = InvalidateRect(Some(hwnd), None, true);
                    }
                    Ok(Cmd::Close) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                // Stay above the taskbar and anything that took the front, without taking the focus.
                if last_top.elapsed() >= Duration::from_secs(1) {
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    last_top = Instant::now();
                }
            }
            let _ = DestroyWindow(hwnd);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Scene;
    use anyhow::{Result, bail};

    pub struct Window;

    impl Window {
        pub fn open(_: (i32, i32, u32, u32), _: Scene) -> Result<Window> {
            bail!("drawn by the window instead")
        }
        pub fn set(&self, _: Scene) {}
        pub fn clicked(&self) -> bool {
            false
        }
    }
}
