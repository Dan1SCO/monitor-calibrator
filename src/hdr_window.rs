//! The program's own HDR patch window: a borderless black window over one screen with one lit rectangle in the middle,
//! its colour given as PQ (SMPTE ST 2084) signal values.
//!
//! Windows: its own Win32 window on its own thread (the main window belongs to the window library), a Direct3D 11
//! flip-model swap chain of 10 bit colour, told the picture is Rec. 2020 PQ (`RGB_FULL_G2084_NONE_P2020`), so the signal
//! is what goes down the cable. No shaders: the frame is cleared black and `ClearView` fills the rectangle.
//! macOS: a borderless window with one layer whose contents are a one-pixel 16 bit image in the PQ colour space and
//! which asks for extended dynamic range; macOS decides how much of it the screen can show.
//!
//! Closing the window (or dropping it) removes it. A window is never opened outside a measurement or the smoke check.

use anyhow::Result;

/// A lit rectangle (`fraction` of the screen's area, centred, same shape as the screen) of PQ colour `code`; the rest
/// is black. A fraction of 0 shows only black.
pub struct PatchWindow {
    inner: imp::Window,
}

impl PatchWindow {
    /// Open over the screen at left, top, width, height (pixels; points on a Mac). Fails with a plain reason when the
    /// system cannot show an HDR picture here.
    pub fn open(rect: (i32, i32, u32, u32)) -> Result<PatchWindow> {
        Ok(PatchWindow {
            inner: imp::Window::open(rect)?,
        })
    }

    pub fn show(&self, fraction: f64, code: [f64; 3]) -> Result<()> {
        self.inner.show(fraction.clamp(0.0, 1.0), code)
    }

    pub fn close(self) {
        drop(self);
    }

    /// The person clicked the window to stop (Windows; a Mac window has no such click yet).
    pub fn aborted(&self) -> bool {
        self.inner.aborted()
    }
}

#[cfg(windows)]
mod imp {
    use anyhow::{Context, Result, anyhow, bail};
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc::{Receiver, Sender, channel},
        },
        thread::JoinHandle,
        time::Duration,
    };
    use windows::{
        Win32::{
            Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::{
                Direct3D::D3D_DRIVER_TYPE_HARDWARE,
                Direct3D11::{
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                    ID3D11Device, ID3D11DeviceContext, ID3D11DeviceContext1,
                    ID3D11RenderTargetView, ID3D11Texture2D,
                },
                Dxgi::{
                    Common::{
                        DXGI_ALPHA_MODE_IGNORE, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
                        DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_SAMPLE_DESC,
                    },
                    DXGI_SCALING_NONE, DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT,
                    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISwapChain3,
                },
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
                PeekMessageW, RegisterClassExW, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage,
                UnregisterClassW, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_POPUP,
            },
        },
        core::{Interface, PCWSTR, w},
    };

    enum Cmd {
        /// Draw, and answer with the result of drawing and presenting.
        Show(f64, [f64; 3], Sender<Result<(), String>>),
        Close,
    }

    pub struct Window {
        tx: Sender<Cmd>,
        join: Option<JoinHandle<()>>,
    }

    impl Window {
        pub fn open(rect: (i32, i32, u32, u32)) -> Result<Window> {
            ABORT.store(false, Ordering::Relaxed);
            let (tx, rx) = channel::<Cmd>();
            let (ready_tx, ready_rx) = channel::<Result<(), String>>();
            let join = std::thread::spawn(move || {
                // SAFETY: the window, device and swap chain are created, used and released on this one thread.
                let r = unsafe { run(rect, &rx, &ready_tx) };
                if let Err(e) = r {
                    let _ = ready_tx.send(Err(format!("{e:#}")));
                }
            });
            match ready_rx.recv_timeout(Duration::from_secs(15)) {
                Ok(Ok(())) => Ok(Window {
                    tx,
                    join: Some(join),
                }),
                Ok(Err(e)) => bail!("{e}"),
                Err(_) => bail!("the HDR window did not open"),
            }
        }

        /// Draw one frame and wait for it to be presented; a failed draw is an error here, so a reading is never taken
        /// of whatever happens to be on the screen.
        pub fn show(&self, fraction: f64, code: [f64; 3]) -> Result<()> {
            let (reply, answer) = channel();
            self.tx
                .send(Cmd::Show(fraction, code, reply))
                .map_err(|_| anyhow!("the HDR window has closed"))?;
            match answer.recv_timeout(Duration::from_secs(10)) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => bail!("the HDR window could not draw: {e}"),
                Err(_) => bail!("the HDR window did not answer"),
            }
        }

        /// A mouse button was pressed on the window: the person wants out (it covers the screen, so there is no other
        /// way to reach the program's Stop button on a single screen).
        pub fn aborted(&self) -> bool {
            ABORT.load(Ordering::Relaxed)
        }
    }

    /// Set by a click on the patch window.
    static ABORT: AtomicBool = AtomicBool::new(false);

    impl Drop for Window {
        fn drop(&mut self) {
            let _ = self.tx.send(Cmd::Close);
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN: a click means stop.
        if matches!(m, 0x0201 | 0x0204 | 0x0207) {
            ABORT.store(true, Ordering::Relaxed);
        }
        // SAFETY: the default handler for every message.
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    struct Gfx {
        device: ID3D11Device,
        ctx: ID3D11DeviceContext,
        ctx1: ID3D11DeviceContext1,
        chain: IDXGISwapChain3,
        w: u32,
        h: u32,
    }

    impl Gfx {
        unsafe fn draw(&self, fraction: f64, code: [f64; 3]) -> Result<()> {
            // SAFETY: calls on objects this thread owns; the render target view lives only inside this function.
            unsafe {
                let tex: ID3D11Texture2D = self.chain.GetBuffer(0)?;
                let mut rtv: Option<ID3D11RenderTargetView> = None;
                self.device
                    .CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
                let rtv = rtv.context("no render target")?;
                self.ctx.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 1.0]);
                if fraction > 0.0 {
                    let s = fraction.sqrt();
                    let (pw, ph) = (
                        (self.w as f64 * s).round() as i32,
                        (self.h as f64 * s).round() as i32,
                    );
                    let (l, t) = ((self.w as i32 - pw) / 2, (self.h as i32 - ph) / 2);
                    let r = RECT {
                        left: l,
                        top: t,
                        right: l + pw,
                        bottom: t + ph,
                    };
                    let c = [code[0] as f32, code[1] as f32, code[2] as f32, 1.0];
                    self.ctx1.ClearView(&rtv, &c, Some(&[r]));
                }
                self.chain
                    .Present(1, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0))
                    .ok()?;
            }
            Ok(())
        }
    }

    unsafe fn run(
        rect: (i32, i32, u32, u32),
        rx: &Receiver<Cmd>,
        ready: &Sender<Result<(), String>>,
    ) -> Result<()> {
        // SAFETY: plain Win32 and Direct3D calls on this thread; every object is released when it goes out of scope,
        // and the window is destroyed before the class is removed.
        unsafe {
            let hinst: HMODULE = GetModuleHandleW(None)?;
            let class = w!("MonitorCalibratorHdrPatch");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                bail!("Windows would not register the patch window");
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                PCWSTR::null(),
                WS_POPUP,
                rect.0,
                rect.1,
                rect.2 as i32,
                rect.3 as i32,
                None,
                None,
                Some(hinst.into()),
                None,
            )?;
            let result = (|| -> Result<Gfx> {
                let mut device = None;
                let mut ctx = None;
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut ctx),
                )?;
                let device: ID3D11Device = device.context("no Direct3D device")?;
                let ctx: ID3D11DeviceContext = ctx.context("no Direct3D context")?;
                let ctx1: ID3D11DeviceContext1 = ctx.cast()?;
                let dxgi: IDXGIDevice = device.cast()?;
                let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: rect.2,
                    Height: rect.3,
                    Format: DXGI_FORMAT_R10G10B10A2_UNORM,
                    Stereo: false.into(),
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_NONE,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    Flags: 0,
                };
                let chain: IDXGISwapChain3 = factory
                    .CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?
                    .cast()?;
                let support =
                    chain.CheckColorSpaceSupport(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)?;
                if support & DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT.0 as u32 == 0 {
                    bail!(
                        "this screen's connection cannot take an HDR (PQ) picture from this program"
                    );
                }
                chain.SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)?;
                Ok(Gfx {
                    device,
                    ctx,
                    ctx1,
                    chain,
                    w: rect.2,
                    h: rect.3,
                })
            })();
            let gfx = match result {
                Ok(g) => g,
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    let _ = UnregisterClassW(class, Some(hinst.into()));
                    return Err(e);
                }
            };
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            gfx.draw(0.0, [0.0; 3])?;
            let _ = ready.send(Ok(()));
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                match rx.recv_timeout(Duration::from_millis(15)) {
                    Ok(Cmd::Show(f, c, reply)) => {
                        let _ = reply.send(gfx.draw(f, c).map_err(|e| format!("{e:#}")));
                    }
                    Ok(Cmd::Close) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
            drop(gfx);
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(class, Some(hinst.into()));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use anyhow::{Result, bail};
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const u8) -> *mut c_void;
        fn sel_registerName(name: *const u8) -> *mut c_void;
        fn objc_msgSend();
    }
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataCreate(alloc: *const c_void, bytes: *const u8, len: isize) -> *const c_void;
        fn CFRelease(o: *const c_void);
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        static kCGColorSpaceITUR_2100_PQ: *const c_void;
        fn CGColorSpaceCreateWithName(name: *const c_void) -> *mut c_void;
        fn CGDataProviderCreateWithCFData(data: *const c_void) -> *mut c_void;
        fn CGImageCreate(
            w: usize,
            h: usize,
            bits_per_component: usize,
            bits_per_pixel: usize,
            bytes_per_row: usize,
            space: *mut c_void,
            bitmap_info: u32,
            provider: *mut c_void,
            decode: *const f64,
            interpolate: bool,
            intent: i32,
        ) -> *mut c_void;
        fn CGImageRelease(i: *mut c_void);
        fn CGColorSpaceRelease(s: *mut c_void);
        fn CGDataProviderRelease(p: *mut c_void);
        fn CGMainDisplayID() -> u32;
        fn CGDisplayPixelsHigh(id: u32) -> usize;
    }
    #[link(name = "System")]
    unsafe extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_sync_f(
            queue: *const c_void,
            ctx: *mut c_void,
            work: extern "C" fn(*mut c_void),
        );
    }

    type Msg0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
    type MsgP = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void;
    type MsgB = unsafe extern "C" fn(*mut c_void, *mut c_void, bool);
    type MsgI = unsafe extern "C" fn(*mut c_void, *mut c_void, isize);
    type MsgInit =
        unsafe extern "C" fn(*mut c_void, *mut c_void, Rect, usize, usize, bool) -> *mut c_void;
    type MsgRB = unsafe extern "C" fn(*mut c_void, *mut c_void, Rect, bool);

    fn sel(n: &str) -> *mut c_void {
        // SAFETY: the name is NUL-terminated below.
        unsafe { sel_registerName(format!("{n}\0").as_ptr()) }
    }

    /// What the main thread is asked to do, with its inputs and answer.
    struct Job {
        what: What,
        window: *mut c_void,
        layer: *mut c_void,
        rect: (i32, i32, u32, u32),
        fraction: f64,
        code: [f64; 3],
        ok: bool,
    }
    enum What {
        Open,
        Show,
        Close,
    }

    extern "C" fn on_main(ctx: *mut c_void) {
        // SAFETY: `ctx` is the `Job` of the caller, which waits for this call (dispatch_sync) and owns it.
        let j = unsafe { &mut *(ctx as *mut Job) };
        // SAFETY: AppKit and Core Animation calls on the main thread, following their documented signatures;
        // objc_msgSend is cast to each call's own type.
        unsafe {
            let m0: Msg0 = std::mem::transmute(objc_msgSend as *const ());
            let mp: MsgP = std::mem::transmute(objc_msgSend as *const ());
            let mb: MsgB = std::mem::transmute(objc_msgSend as *const ());
            let mi: MsgI = std::mem::transmute(objc_msgSend as *const ());
            let minit: MsgInit = std::mem::transmute(objc_msgSend as *const ());
            let mrb: MsgRB = std::mem::transmute(objc_msgSend as *const ());
            match j.what {
                What::Open => {
                    // CoreGraphics counts from the top left of the main screen; AppKit from the bottom left.
                    let main_h = CGDisplayPixelsHigh(CGMainDisplayID()) as f64;
                    let (x, y, w, h) = (
                        j.rect.0 as f64,
                        j.rect.1 as f64,
                        j.rect.2 as f64,
                        j.rect.3 as f64,
                    );
                    let frame = Rect {
                        x,
                        y: main_h - (y + h),
                        w,
                        h,
                    };
                    let win = m0(objc_getClass(c"NSWindow".as_ptr().cast()), sel("alloc"));
                    let win = minit(
                        win,
                        sel("initWithContentRect:styleMask:backing:defer:"),
                        frame,
                        0,
                        2,
                        false,
                    );
                    if win.is_null() {
                        j.ok = false;
                        return;
                    }
                    let black = m0(objc_getClass(c"NSColor".as_ptr().cast()), sel("blackColor"));
                    mp(win, sel("setBackgroundColor:"), black);
                    mb(win, sel("setOpaque:"), true);
                    mi(win, sel("setLevel:"), 1000);
                    mb(win, sel("setReleasedWhenClosed:"), false);
                    let view = m0(win, sel("contentView"));
                    mb(view, sel("setWantsLayer:"), true);
                    let layer = m0(objc_getClass(c"CALayer".as_ptr().cast()), sel("layer"));
                    mb(layer, sel("setWantsExtendedDynamicRangeContent:"), true);
                    let host = m0(view, sel("layer"));
                    mp(host, sel("addSublayer:"), layer);
                    mp(win, sel("orderFrontRegardless"), std::ptr::null_mut());
                    j.window = win;
                    j.layer = layer;
                    j.ok = true;
                }
                What::Show => {
                    let (w, h) = (j.rect.2 as f64, j.rect.3 as f64);
                    let s = j.fraction.sqrt();
                    let (pw, ph) = (w * s, h * s);
                    mrb(
                        j.layer,
                        sel("setFrame:"),
                        Rect {
                            x: (w - pw) / 2.0,
                            y: (h - ph) / 2.0,
                            w: pw,
                            h: ph,
                        },
                        false,
                    );
                    mb(j.layer, sel("setHidden:"), j.fraction <= 0.0);
                    // A one-pixel 16 bit image in the PQ colour space, stretched over the layer.
                    let px: Vec<u8> = j
                        .code
                        .iter()
                        .chain(std::iter::once(&1.0))
                        .flat_map(|v| ((v * 65535.0).round() as u16).to_be_bytes())
                        .collect();
                    let space = CGColorSpaceCreateWithName(kCGColorSpaceITUR_2100_PQ);
                    // CFData copies the bytes, so the image stays valid after `px` is gone.
                    let data = CFDataCreate(std::ptr::null(), px.as_ptr(), px.len() as isize);
                    let prov = CGDataProviderCreateWithCFData(data);
                    CFRelease(data);
                    // 16 bit big-endian components, alpha slot skipped (kCGImageAlphaNoneSkipLast | kCGBitmapByteOrder16Big).
                    let img = CGImageCreate(
                        1,
                        1,
                        16,
                        64,
                        8,
                        space,
                        0x3005,
                        prov,
                        std::ptr::null(),
                        false,
                        0,
                    );
                    if !img.is_null() {
                        mp(j.layer, sel("setContents:"), img);
                        CGImageRelease(img);
                    }
                    CGDataProviderRelease(prov);
                    CGColorSpaceRelease(space);
                    j.ok = true;
                }
                What::Close => {
                    mp(j.window, sel("close"), std::ptr::null_mut());
                    j.ok = true;
                }
            }
        }
    }

    fn on_main_thread(j: &mut Job) {
        // SAFETY: dispatch_sync on the main queue from another thread; the main thread is the window library's event
        // loop and is not waiting on this one, so it cannot deadlock.
        unsafe { dispatch_sync_f(&raw const _dispatch_main_q, (j as *mut Job).cast(), on_main) };
    }

    pub struct Window {
        window: *mut c_void,
        layer: *mut c_void,
        rect: (i32, i32, u32, u32),
    }

    // SAFETY: the pointers are only handed to the main thread through `on_main_thread`.
    unsafe impl Send for Window {}

    impl Window {
        pub fn open(rect: (i32, i32, u32, u32)) -> Result<Window> {
            let mut j = Job {
                what: What::Open,
                window: std::ptr::null_mut(),
                layer: std::ptr::null_mut(),
                rect,
                fraction: 0.0,
                code: [0.0; 3],
                ok: false,
            };
            on_main_thread(&mut j);
            if !j.ok {
                bail!("macOS would not open the HDR window");
            }
            Ok(Window {
                window: j.window,
                layer: j.layer,
                rect,
            })
        }

        pub fn show(&self, fraction: f64, code: [f64; 3]) -> Result<()> {
            let mut j = Job {
                what: What::Show,
                window: self.window,
                layer: self.layer,
                rect: self.rect,
                fraction,
                code,
                ok: false,
            };
            on_main_thread(&mut j);
            if j.ok {
                Ok(())
            } else {
                bail!("the HDR window did not update")
            }
        }

        /// A Mac window has no stop click yet: the person stops from the program's own window or by closing it.
        pub fn aborted(&self) -> bool {
            false
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            let mut j = Job {
                what: What::Close,
                window: self.window,
                layer: self.layer,
                rect: self.rect,
                fraction: 0.0,
                code: [0.0; 3],
                ok: false,
            };
            on_main_thread(&mut j);
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use anyhow::{Result, bail};

    pub struct Window;

    impl Window {
        pub fn open(_: (i32, i32, u32, u32)) -> Result<Window> {
            bail!("the HDR patch window is only built for Windows and macOS")
        }

        pub fn show(&self, _: f64, _: [f64; 3]) -> Result<()> {
            Ok(())
        }

        pub fn aborted(&self) -> bool {
            false
        }
    }
}
