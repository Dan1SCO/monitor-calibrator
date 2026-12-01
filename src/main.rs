//! Command-line entry: only reads arguments and calls the library. The GUI wizard joins these in a later stage.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use monitor_calibrator::{
    analyse, argyll,
    changes::{
        Applier, Card, ChangeLog, Class, Device, Plan, Proposal, Rules, Snapshot, Value, WriterSet,
    },
    comfort_cli, data,
    ddc::{self, DEFAULT_READS, Ddc},
    display::{self, Display},
    extras_cli, loader, naming, paths, persist_cli, prechecks, prepare, profile,
    report::{Assessment, DisplayResult},
    results::{self, RunDir},
    solve,
    ti3::Ti3,
    undo,
    writers::{DdcWriter, LoaderWriter},
};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(version, about = "Portable monitor calibration kit")]
struct Cli {
    /// With no command the window opens.
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Open the window (the same as running with no command).
    Gui {
        /// Jump to this step, save a PNG of the window to the path after it has drawn, and quit.
        #[arg(long, num_args = 2, value_names = ["STEP", "PNG"])]
        shot: Option<Vec<String>>,
        /// Window size in points, for example 720x560.
        #[arg(long)]
        size: Option<String>,
        /// Screenshot runs: draw at this scale (1.5 is Windows' 150 %), the window keeps its size in points.
        #[arg(long)]
        scale: Option<f32>,
        /// Screenshot runs: "light" or "dark" instead of the system's choice.
        #[arg(long)]
        theme: Option<String>,
        /// Read this screen's menu-only settings with the colorimeter (number from `detect`), print them, keep them as
        /// the screen's reference and quit. Needs the window for the white surround; changes nothing on the screen.
        #[arg(long, value_name = "DISPLAY")]
        measure_settings: Option<usize>,
    },
    /// Replay a saved dispcal log through the progress parser (reads the file only).
    ProgressReplay { log: PathBuf },
    /// Walk the step list for every goal and check that each step has its words. Reads data files only.
    FlowCheck,
    /// Switch the Windows calibration loader on. This is what the shield button runs with the administrator prompt.
    EnableLoader,
    /// List the displays: EDID name, size, refresh rate, HDR state, matched data file and warnings (read-only).
    Detect {
        #[arg(long)]
        json: bool,
    },
    /// Read DDC values from one display (read-only).
    DdcRead {
        /// Display number from `detect` (1 is the first).
        #[arg(long, default_value_t = 1)]
        display: usize,
        /// Hex codes, comma separated (default: the standard settings).
        #[arg(long)]
        codes: Option<String>,
        /// Also read the capability string.
        #[arg(long)]
        caps: bool,
    },
    /// Read every DDC code from 0x00 to 0xFF of one display and list the ones that answer (read-only, slow).
    DdcSweep {
        /// Display number from `detect` (1 is the first).
        #[arg(long, default_value_t = 1)]
        display: usize,
    },
    /// Say whether a DDC write would be allowed. Writes nothing; --apply is the only way to write.
    DdcWrite {
        /// Hex code, for example 10.
        code: String,
        value: u32,
        #[arg(long, default_value_t = 1)]
        display: usize,
        /// Really write (after the policy check, with a read-back). Never used by the smoke tests.
        #[arg(long)]
        apply: bool,
    },
    /// Check a write against the policy for a given capability string, without touching any monitor.
    DdcCheck {
        code: String,
        value: u32,
        /// A capability string; without it the check shows that an unknown capability list refuses every write.
        #[arg(long)]
        caps: Option<String>,
    },
    /// Show the displays and colorimeters ArgyllCMS sees (reads the tools' usage text; measures nothing).
    ArgyllList,
    /// Make a stick: download the pinned ArgyllCMS builds (SHA-256 checked), unpack them, copy `data/`, the
    /// instructions and the programs.
    PrepareStick {
        /// Stick folder (default: the project or stick root).
        #[arg(long)]
        dest: Option<PathBuf>,
        /// Folder for the downloaded archives (default: `tools/downloads` in the project, not on the stick).
        #[arg(long)]
        cache: Option<PathBuf>,
        /// One platform folder only: win, mac-arm64 or mac-x64.
        #[arg(long)]
        only: Option<String>,
        /// The Windows program to put on the stick (default: target/release/monitor-calibrator.exe if built).
        #[arg(long)]
        win_exe: Option<PathBuf>,
        /// A finished `Monitor Calibrator.app` to put on the stick.
        #[arg(long)]
        mac_app: Option<PathBuf>,
        /// The Linux x86_64 program to put on the stick (with a double-click launcher).
        #[arg(long)]
        linux_bin: Option<PathBuf>,
    },
    /// Show whether this process is running portable or installed, and this computer's per-user install paths (read-only).
    InstallStatus,
    /// Install the program, data, and this computer's colour tools for the current user (no admin required).
    Install {
        /// Skip creating a Start Menu shortcut / desktop entry.
        #[arg(long)]
        no_launcher: bool,
        /// Skip copying existing Displays/ data from the stick.
        #[arg(long)]
        no_copy_displays: bool,
        /// Also add a per-user sign-in setup check (`startup-check --at-sign-in --apply`).
        #[arg(long)]
        startup_check: bool,
    },
    /// Remove the per-user installation, launchers, and sign-in check entry.
    Uninstall {
        /// Also delete the local Displays/ folder (backups and reports).
        #[arg(long)]
        remove_data: bool,
    },
    /// Physical colour palette (ColorChecker Classic 24) check and viewing-light advice. Reads files only.
    PaletteCheck {
        /// Evaluate a saved .ti3 measurement (colorchecker.ti1 or verify.ti1) against all 24 ColorChecker patches.
        #[arg(long)]
        ti3: Option<PathBuf>,
        /// Measured ambient room light on the physical palette, in lux.
        #[arg(long)]
        lux: Option<f64>,
        /// Optional room-light white point as "x,y".
        #[arg(long)]
        xy: Option<String>,
    },
    /// Build `Monitor Calibrator.app` from one macOS program, or two (arm64 and x86_64) joined into a universal one.
    PackageMacApp {
        /// Folder to build the app in.
        #[arg(long)]
        out: PathBuf,
        /// A macOS program; give twice for a universal app.
        #[arg(long = "bin", required = true)]
        bins: Vec<PathBuf>,
    },
    /// Analyse one dispread measurement (.ti3): white, gamma per step, contrast, colour range.
    Analyse {
        ti3: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// The white-point gain solve for one measurement: the next RGB gains.
    Solve {
        ti3: PathBuf,
        /// Current gains in percent, "r,g,b".
        #[arg(long, default_value = "100,100,100")]
        gains: String,
        /// A measurement from an additive mode whose primaries stand in for this one.
        #[arg(long)]
        reference: Option<PathBuf>,
    },
    /// Write a report page: from measurements, or from an existing assessment.json in --out.
    Report {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        after: Option<PathBuf>,
        #[arg(long)]
        before: Option<PathBuf>,
        #[arg(long, default_value = "Display")]
        name: String,
        #[arg(long, default_value = "Calibration target")]
        target: String,
    },
    /// Measure one screen as it is (the verification patches, nothing changed) and write its check report.
    CheckScreen {
        /// The screen's number in `detect`.
        display: usize,
        #[arg(long, default_value = "standard")]
        target: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Draw the before and after report from the real readings in data/demo (reads files only).
    ReportDemo {
        #[arg(long, default_value = "docs/report-demo")]
        out: PathBuf,
        /// Change nothing: fail when the reports in `out`, or the pictures taken of them, are older than their inputs.
        #[arg(long)]
        check: bool,
    },
    /// Show the state of the Windows calibration loader (read-only).
    LoaderState,
    /// Write a title into a colour profile's description, in place (the calibration does this to its finished
    /// profile so the title can carry a middle dot). Touches only the file named.
    ProfileTitle { profile: PathBuf, title: String },
    /// Check the monitor library: how many models, panels and corrections, every problem found, and which model
    /// each connected screen is matched to. Reads files only.
    Library,
    /// Show the change log of one screen: the recent changes (newest first) and what a start-up check would offer to
    /// put back. Reads the log only; nothing is put back.
    Changes {
        /// Display number from `detect` (1 is the first).
        #[arg(long, default_value_t = 1)]
        display: usize,
    },
    /// The observers, and what each does with each kind of correction file (reads data only).
    Observers,
    /// The saved references (the kit's and the ones on the stick) and what each costs with the given observer and
    /// correction file (reads files only).
    References {
        #[arg(long, default_value = "1931_2")]
        observer: String,
        /// The correction file's name.
        #[arg(long, default_value = "")]
        correction: String,
    },
    /// PASS or FAIL of one measurement (.ti3) against a target (reads the file only).
    Validate {
        ti3: PathBuf,
        /// power, bt1886 or srgb.
        #[arg(long, default_value = "bt1886")]
        curve: String,
        #[arg(long, default_value_t = 2.4)]
        gamma: f64,
        /// Goal white as "x,y" (default D65).
        #[arg(long)]
        white: Option<String>,
        /// Brightness goal in cd/m2.
        #[arg(long)]
        nits: Option<f64>,
        #[arg(long, default_value = "1931_2")]
        observer: String,
    },
    /// The points of the evenness grid with their dispread positions; with --readings, the colour-coded result of a
    /// JSON list of readings (reads files only).
    Evenness {
        #[arg(long)]
        grid: Option<String>,
        #[arg(long)]
        readings: Option<PathBuf>,
    },
    /// Which screens on the stick are due a check today, from their history (reads files only).
    Reminders,
    /// The room-light bands, and with --lux which target a reading suggests (numbers only; measures nothing).
    Ambient {
        #[arg(long)]
        lux: Option<f64>,
        /// The computer's name for a built-in screen, for example "MacBook Air Apple M5".
        #[arg(long)]
        computer: Option<String>,
    },
    /// Check my setup: for every screen, whether its calibration is loaded (a read-back), its refresh rate, the
    /// calibration loader, and on a Mac the pre-checks. Reads only.
    CheckSetup,
    /// How each connected screen's monitor keeps the settings the kit sets (the strategy, where it comes from, what the
    /// last power test found). Reads only.
    Persist,
    /// What the window looks at when it opens: every screen against what the kit last left on it (calibration on the
    /// screen, refresh rate, the monitor's own settings). Reads only; --apply puts back what drifted through the
    /// safe-change engine (its card is printed, and --apply is its confirm button).
    StartupCheck {
        /// What a sign-in entry would run: does nothing unless "Put my settings back when I sign in" is on, and never
        /// changes a refresh rate.
        #[arg(long)]
        at_sign_in: bool,
        #[arg(long)]
        apply: bool,
    },
    /// The power test: `before` reads everything and keeps it on disk, `after` reads again once the monitor was switched
    /// off and on and says which settings were kept. Reads only; learns into Displays/persist.json.
    PowerTest {
        /// before or after.
        half: String,
        /// For `after`: what was done, monitor_off or restart.
        #[arg(long, default_value = "monitor_off")]
        how: String,
    },
    /// A saved .ti3: the screen's coverage of each standard in u'v' (reads the file only).
    Gamut { ti3: PathBuf },
    /// The white to type into Apple's Fine-Tune Calibration (numbers only).
    AppleFineTune {
        #[arg(long)]
        xy: String,
        #[arg(long)]
        nits: f64,
        /// The computer's name for a built-in screen, or the external screen's own name.
        #[arg(long, default_value = "MacBook Pro Apple M4 Max")]
        computer: String,
    },
    /// The day and night profiles each connected screen holds (reads the stick only).
    DayNight,
    /// Each screen's HDR state and the HDR profile Windows holds for it (reads only).
    HdrInfo,
    /// The HDR measurement's patches for a made-up screen (numbers only).
    HdrPlan,
    /// What a JSON list of HDR readings says (peak per window size, PQ tracking, clip point, console numbers).
    HdrAnalyse {
        readings: PathBuf,
        /// The colorimeter's top reading in cd/m2 (default from data/hdr.toml).
        #[arg(long)]
        meter_max: Option<f64>,
    },
    /// Write the Windows HDR profile for a JSON list of readings as a new file (installs nothing).
    HdrProfile {
        readings: PathBuf,
        #[arg(long)]
        name: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Open the HDR patch window for a moment over a small rectangle, to check that it works. Shows one dim patch.
    HdrWindow {
        #[arg(long, default_value_t = 200)]
        x: i32,
        #[arg(long, default_value_t = 200)]
        y: i32,
        #[arg(long, default_value_t = 480)]
        width: u32,
        #[arg(long, default_value_t = 270)]
        height: u32,
        #[arg(long, default_value_t = 20.0)]
        nits: f64,
        #[arg(long, default_value_t = 2)]
        seconds: u64,
    },
    /// The televisions in the library, or the picture guidance for one (reads the library only).
    TvGuide {
        /// Part of a model name or its library name.
        model: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Write the USB pattern pack (PNG stills, and the Rec. 709 video when ffmpeg is found) to a folder. Touches no screen.
    TvPatterns {
        #[arg(long)]
        out: PathBuf,
        /// A size from data/patterns.toml ("4K" or "Full HD").
        #[arg(long)]
        size: Option<String>,
        #[arg(long)]
        video: bool,
    },
    /// The live white-balance meter's advice for one reading of a grey step (numbers only).
    TvWb {
        /// The reading's chromaticity "x,y".
        #[arg(long)]
        xy: String,
        /// Its luminance in cd/m2.
        #[arg(long)]
        nits: f64,
        /// The grey step in percent of white.
        #[arg(long)]
        ire: f64,
        /// The TV's white and black in cd/m2, for the brightness arrow.
        #[arg(long)]
        white: f64,
        #[arg(long, default_value_t = 0.0)]
        black: f64,
        #[arg(long, default_value_t = 2.4)]
        gamma: f64,
        /// two_point, ten_point or twenty_point: which control of that menu the step belongs to.
        #[arg(long, default_value = "ten_point")]
        menu: String,
    },
    /// The HDMI range verdict for readings "code:cd/m2,code:cd/m2,..." of full-range grey codes (numbers only).
    TvRange { readings: String },
    /// A whole TV session against a model TV in memory: backup, plan, the Changes card, apply with read-back, put back,
    /// cleanup. Sends nothing to any device.
    TvPlan {
        /// lg, sony or samsung.
        #[arg(long)]
        brand: String,
        /// A folder for the files it writes.
        #[arg(long)]
        work: PathBuf,
        /// Changes as setting=value, for example picture.backlight=40.
        #[arg(long = "set")]
        set: Vec<String>,
        /// A setting the model TV ignores writes to (shows the stop and put-back).
        #[arg(long)]
        ignore: Vec<String>,
        /// Put the changes back afterwards.
        #[arg(long)]
        put_back: bool,
        /// Also open the pattern tools of the brand on the model TV and close them at the end.
        #[arg(long)]
        tools: bool,
    },
    /// What the guard allows and refuses to send to each brand (no connection is made).
    TvGuard,
    /// The USB capture devices this computer has (lists them with ffmpeg; opens none).
    SignalDevices,
    /// Write the grey steps picture (and its Rec. 709 video when ffmpeg is found) to a folder. Touches no screen.
    SignalWedge {
        #[arg(long)]
        out: PathBuf,
    },
    /// What the signal check says about a raw frame file, or about a made-up capture (video, full, cut, lifted, flat).
    SignalAnalyse {
        #[arg(long)]
        raw: Option<PathBuf>,
        #[arg(long, default_value = "1920x1080")]
        size: String,
        #[arg(long, default_value = "yuyv422")]
        format: String,
        #[arg(long)]
        synthetic: Option<String>,
    },
    /// Open one capture device, read one frame and say what arrives (the only signal command that opens a device).
    SignalCapture { device: String },
    /// What each brand's session closes at the end (reads data only).
    TvCleanup { brand: Option<String> },
    /// How a screen of this size, that nothing else matches, is treated.
    SmallCheck {
        #[arg(long)]
        inches: Option<f64>,
        /// A library model such as dell/c1422h.
        #[arg(long)]
        model: Option<String>,
    },
    /// The 3D LUT choices and presets (reads data/lut.toml only).
    LutOptions,
    /// Make a 3D LUT from a screen's measured profile and check it. Writes only new files (the table in --out, scratch
    /// files in --work); changes no screen.
    Lut {
        /// The screen's measured profile (.icm).
        profile: PathBuf,
        /// The screen's friendly name, for the file name.
        #[arg(long)]
        name: String,
        #[arg(long)]
        preset: Option<String>,
        #[arg(long)]
        input: Option<String>,
        #[arg(long)]
        curve: Option<String>,
        #[arg(long)]
        range: Option<String>,
        #[arg(long)]
        format: Option<String>,
        #[arg(long)]
        size: Option<u32>,
        /// The screen's .cal file; with --baked the table carries these curves.
        #[arg(long)]
        cal: Option<PathBuf>,
        #[arg(long)]
        baked: bool,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        work: PathBuf,
    },
    /// Make a screen's day or night profile its own and load its curves. Without --apply it only says what it
    /// would do. This is the one command here that changes a screen.
    SwitchProfile {
        slot: String,
        /// Display number from `detect` (1 is the first).
        #[arg(long, default_value_t = 1)]
        display: usize,
        #[arg(long)]
        apply: bool,
    },
    /// Compare a reading of a screen with the saved reference of its own model (numbers only; measures nothing).
    MeterCheck {
        #[arg(long, default_value = "msi/mpg-271qr-x50")]
        library: String,
        /// The reading's white as "x,y".
        #[arg(long)]
        xy: String,
        #[arg(long)]
        nits: f64,
    },
    /// What a by-eye nudge would do: the new white, how it is applied and the matched patches (numbers only).
    FineTune {
        /// The screen's goal white as "x,y".
        #[arg(long, default_value = "0.3127,0.3290")]
        base: String,
        #[arg(long, default_value_t = 0.0)]
        du: f64,
        #[arg(long, default_value_t = 0.0)]
        dv: f64,
        /// The monitor has colour gains it can be nudged with.
        #[arg(long)]
        gains: bool,
        /// White brightness of this screen and of the one it is compared with, in cd/m2.
        #[arg(long, default_value_t = 127.6)]
        nits: f64,
        #[arg(long, default_value_t = 100.0)]
        other_nits: f64,
        #[arg(long, default_value_t = 2.4)]
        gamma: f64,
        /// This screen's primaries "rx,ry,gx,gy,bx,by", to work out the colour of its patch.
        #[arg(long)]
        primaries: Option<String>,
    },
}

fn parse_hex(s: &str) -> Result<u8> {
    u8::from_str_radix(s.trim_start_matches("0x"), 16)
        .with_context(|| format!("not a hex code: {s}"))
}

fn pick(displays: &[Display], n: usize) -> Result<&Display> {
    displays
        .get(n.wrapping_sub(1))
        .with_context(|| format!("no display number {n} ({} found)", displays.len()))
}

fn detect(json: bool) -> Result<()> {
    let displays = display::list()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&displays)?);
        return Ok(());
    }
    let (monitors, bad_files) = data::monitors().unwrap_or_default();
    for b in &bad_files {
        println!("! monitor data file skipped: {b}");
    }
    let panels = data::panel_types().unwrap_or_default();
    let texts = data::Texts::load().ok();
    // Read-only: the names are worked out as the window works them out, and nothing is kept.
    let friendly_names = naming::cli_names(&displays, &monitors, false);
    for (i, d) in displays.iter().enumerate() {
        println!(
            "{}. {}{}",
            i + 1,
            d.name,
            if d.primary { " (main)" } else { "" }
        );
        println!("   id {}   system name {}", d.monitor_id(), d.gdi_name);
        println!(
            "   {}x{} at {},{}   refresh {:.0} Hz (best {:.0} Hz)   {}",
            d.width,
            d.height,
            d.x,
            d.y,
            d.refresh_hz,
            d.max_refresh_hz,
            if d.built_in { "built-in" } else { "external" }
        );
        match &d.hdr {
            Some(h) => println!(
                "   HDR: {}",
                if h.enabled {
                    "on"
                } else if h.wide_colour {
                    "off (supported; Windows drives this screen in its wide-colour mode)"
                } else if h.supported {
                    "off (supported)"
                } else {
                    "not supported"
                }
            ),
            None => println!("   HDR: unknown"),
        }
        if let Some(e) = d.edid.as_ref().filter(|e| e.year > 0) {
            println!(
                "   EDID: {} {:04X}, made {}/{}, {}x{} cm, panel white xy {:.4},{:.4}",
                e.vendor,
                e.product,
                e.week,
                e.year,
                e.width_cm,
                e.height_cm,
                e.white_xy[0],
                e.white_xy[1]
            );
        }
        if let Some(e) = d.edid.as_ref().filter(|e| e.year == 0) {
            // No EDID bytes (macOS on Apple Silicon): the ids the system gives stand in for them.
            println!(
                "   ids from the system: {} {:04X}, serial {:08X}",
                e.vendor, e.product, e.serial_number
            );
        }
        let m = data::monitor_for(&monitors, d);
        match m {
            Some(m) => {
                println!(
                    "   library: {} [{}], panel {} ({})",
                    m.name,
                    m.slug,
                    m.panel_id.as_deref().unwrap_or("not named"),
                    if m.panel_tech.is_empty() {
                        "type unknown"
                    } else {
                        &m.panel_tech
                    }
                );
                if let Some(n) = &m.pick_note {
                    println!("   correction pick: {n}");
                }
            }
            None => println!("   library: no match for this model; the panel type is asked for"),
        }
        println!("   friendly name: {}", friendly_names[i]);
        match data::ccss_for(m, &panels) {
            Some(c) => println!(
                "   colorimeter correction: {}",
                c.file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
            None => println!("   colorimeter correction: none known (the program will warn)"),
        }
        if let Some(f) = m.and_then(data::ccss_missing) {
            println!("   ! the correction file {f} named in the data file is not on the stick");
        }
        match profile::current(d) {
            Ok(Some(p)) => println!("   user's colour profile: {}", p.display()),
            Ok(None) => {
                println!("   user's colour profile: none (the system's or the factory one)")
            }
            Err(e) => println!("   user's colour profile: unknown ({e:#})"),
        }
        for key in prechecks::warnings(d, m) {
            let line = texts
                .as_ref()
                .map_or_else(|| key.to_string(), |t| t.get(key));
            println!("   ! {line}");
        }
    }
    println!(
        "Windows calibration loader: {}",
        match loader::state() {
            Some(true) => "on",
            Some(false) => "off",
            None => "not applicable",
        }
    );
    Ok(())
}

fn ddc_read(n: usize, codes: Option<String>, caps: bool) -> Result<()> {
    let displays = display::list()?;
    let d = pick(&displays, n)?;
    let mut ddc = Ddc::open(d)?;
    println!("display {n}: {}", d.name);
    if caps {
        let c = ddc.load_caps()?;
        println!("caps: {}", c.raw);
        println!(
            "listed codes: {}",
            c.vcp
                .keys()
                .map(|k| format!("{k:02X}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    let list: Vec<u8> = match codes {
        Some(c) => c
            .split(',')
            .map(|s| parse_hex(s.trim()))
            .collect::<Result<_>>()?,
        None => DEFAULT_READS.to_vec(),
    };
    for code in list {
        match ddc.read(code) {
            Ok(v) => println!("{code:02X}: cur={} max={}", v.cur, v.max),
            Err(_) => println!("{code:02X}: no answer"),
        }
    }
    Ok(())
}

fn ddc_write(code: &str, value: u32, n: usize, apply: bool) -> Result<()> {
    let code = parse_hex(code)?;
    let displays = display::list()?;
    let d = pick(&displays, n)?;
    let monitors = data::monitors()?.0;
    let allowed = data::monitor_for(&monitors, d).and_then(|m| m.ddc_allowed.clone());
    // A standard-range check that needs no monitor access: manufacturer and unlisted codes stop here.
    ddc::check_write(
        code,
        value,
        Some(&ddc::Caps {
            vcp: ddc::ALLOWED_WRITES.iter().map(|c| (*c, vec![])).collect(),
            ..Default::default()
        }),
        allowed.as_deref(),
    )
    .map_err(|e| anyhow::anyhow!("refused: {e}"))?;
    if !apply {
        println!(
            "allowed by the program's own list (the monitor's capability list is checked at write time); nothing was written (no --apply)"
        );
        return Ok(());
    }
    // The same route as the window's: snapshot, plan, card, then one write with a read-back, all in the change log.
    let mut ddc = Ddc::open(d)?;
    ddc.load_caps()?;
    let (rules, nm) = (Rules::load(), naming::Naming::load());
    let name = naming::cli_names(&displays, &monitors, true)[n - 1].clone();
    let device = Device {
        key: format!("{}#{}", d.monitor_id(), d.instance),
        name: name.clone(),
    };
    let dirs = naming::DisplayDirs::new(&nm, &name);
    dirs.create()?;
    // The same strategy the window uses, so the command line sends the save command exactly when the window would.
    let save = persist_cli::save_wanted(d, &monitors, ddc.caps.as_ref());
    let mut set = WriterSet::new().with(DdcWriter::new(ddc, allowed, save));
    let snap = Snapshot::take(&rules, "ddc write", &device, &mut set);
    println!(
        "saved {} settings to {}",
        snap.settings.len(),
        snap.save(&dirs, &nm)?.display()
    );
    let plan = Plan::build(
        &rules,
        &mut set,
        "ddc write",
        &device,
        vec![Proposal::ddc(&rules, code, value)],
    );
    let texts = data::Texts::load()?;
    let card = Card::of(&[&plan], &rules, &texts);
    print_card(&card);
    if plan.is_empty() {
        println!("nothing to change");
        return Ok(());
    }
    let mut log = ChangeLog::for_display(&dirs);
    // `--apply` on the command line is the confirm button of the card printed above.
    let mut ap = Applier::new(&mut log, &mut set, "command line", "ddc write", &device)?;
    let out = ap.apply(plan.confirm(&card.confirmed())?);
    if let Some(s) = out.stopped {
        bail!("{} was not kept: {}", s.label, s.why);
    }
    // `apply` has told the monitor to keep it when its data says so and it lists the save command.
    let kept = ap
        .kept
        .as_ref()
        .and_then(monitor_calibrator::jobs::kept_line);
    // A finished command is not a crash: the next start must not offer to put it back.
    log.complete_session("command line")?;
    println!(
        "wrote 0x{code:02X}={value} and read it back; logged in {}",
        log.path().display()
    );
    if let Some(line) = kept {
        println!("{line}");
    }
    Ok(())
}

fn print_card(card: &Card) {
    for dev in &card.devices {
        println!("Changes for {}", dev.name);
        for kind in &dev.kinds {
            println!("  {}", kind.title);
            for r in &kind.rows {
                match &r.refused {
                    Some(why) => println!("    {}: not allowed ({why})", r.setting),
                    None => println!("    {}: {} -> {}", r.setting, r.before, r.after),
                }
            }
        }
    }
}

/// `enable-loader`: switch the Windows calibration loader on, through the same engine and log as every other change.
fn enable_loader() -> Result<()> {
    let (rules, nm) = (Rules::load(), naming::Naming::load());
    let device = Device {
        key: "computer".into(),
        name: "This computer".into(),
    };
    let dirs = naming::DisplayDirs::new(&nm, &device.name);
    dirs.create()?;
    let mut set = WriterSet::new().with(LoaderWriter);
    let plan = Plan::build(
        &rules,
        &mut set,
        "loader",
        &device,
        vec![Proposal::set(
            Class::OsLoader,
            "loader",
            "Windows calibration loader",
            Value::Switch(true),
        )],
    );
    if plan.is_empty() {
        println!("Windows calibration loader: already on (or not applicable)");
        return Ok(());
    }
    let card = Card::of(&[&plan], &rules, &data::Texts::load()?);
    print_card(&card);
    let mut log = ChangeLog::for_display(&dirs);
    let mut ap = Applier::new(&mut log, &mut set, "command line", "loader", &device)?;
    let out = ap.apply(plan.confirm(&card.confirmed())?);
    if let Some(s) = out.stopped {
        bail!("{} was not kept: {}", s.label, s.why);
    }
    println!("Windows calibration loader: on");
    Ok(())
}

fn library_check() -> Result<()> {
    let lib = data::library();
    let screens = lib.models.iter().filter(|m| !m.is_tv).count();
    let tvs = lib.models.len() - screens;
    println!(
        "library: {screens} screen models, {tvs} TV models, {} panels, {} correction picks",
        lib.panels.len(),
        lib.picks.len()
    );
    let ccss = monitor_calibrator::library::ccss_files().len();
    println!("correction files in the library: {ccss}");
    let problems = monitor_calibrator::library::problems(lib);
    for p in &problems {
        println!("! {p}");
    }
    println!("problems: {}", problems.len());
    let (monitors, bad) = data::monitors()?;
    for b in &bad {
        println!("! {b}");
    }
    println!("records built: {}", monitors.len());
    for d in display::list()? {
        let m = data::monitor_for(&monitors, &d);
        println!(
            "{} -> {}",
            d.name,
            m.map_or("no library match".to_string(), |m| format!(
                "{} [{}], correction {}",
                m.name,
                m.slug,
                data::ccss_for(Some(m), &data::panel_types().unwrap_or_default())
                    .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "none".into())
            ))
        );
    }
    Ok(())
}

fn changes_cmd(n: usize) -> Result<()> {
    let displays = display::list()?;
    pick(&displays, n)?;
    let (monitors, _) = data::monitors()?;
    let (nm, rules) = (naming::Naming::load(), Rules::load());
    let name = naming::cli_names(&displays, &monitors, false)[n - 1].clone();
    let dirs = naming::DisplayDirs::new(&nm, &name);
    let log = ChangeLog::for_display(&dirs);
    let texts = data::Texts::load()?;
    println!("{name}: change log {}", log.path().display());
    for r in undo::recent(&log, &rules, &texts) {
        println!(
            "  {} {}: {} {} -> {}{}",
            r.at,
            r.device,
            r.label,
            r.before,
            r.after,
            if r.reverted {
                "  (put back)"
            } else if r.failed {
                "  (not kept)"
            } else {
                ""
            }
        );
    }
    let sheet = undo::UndoSheet::build(&log, &undo::Scope::Unfinished, &texts);
    if sheet.is_empty() {
        println!("nothing was left unfinished");
    }
    for r in &sheet.rows {
        println!(
            "  would offer to put back: {} {} -> {}",
            r.label, r.now, r.back_to
        );
    }
    Ok(())
}

fn ddc_check(code: &str, value: u32, caps: Option<String>) -> Result<()> {
    let code = parse_hex(code)?;
    let parsed = caps.as_deref().map(ddc::parse_caps);
    match ddc::check_write(code, value, parsed.as_ref(), None) {
        Ok(()) => println!("0x{code:02X}={value}: allowed"),
        Err(e) => println!("0x{code:02X}={value}: refused, {e}"),
    }
    Ok(())
}

fn argyll_list() -> Result<()> {
    if let Some((bin, how)) = paths::argyll_found() {
        println!("colour tools: {} ({})", bin.display(), how.words());
    }
    for d in argyll::list_displays()? {
        println!("display {}: {}", d.no, d.description);
    }
    for (n, t) in argyll::list_instruments()? {
        println!("instrument {n}: {t}");
    }
    let ours = display::list()?;
    let list = argyll::list_displays()?;
    for d in &ours {
        println!(
            "{} -> argyll display {:?}",
            d.name,
            argyll::match_display(&list, d)
        );
    }
    Ok(())
}

fn analyse_cmd(path: &Path, json: bool) -> Result<()> {
    let a = analyse::analyse(&Ti3::read(path)?)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&a)?);
    } else {
        println!("{}", a.summary());
        println!(
            "gamma per step (10..90%): {}",
            a.gamma_steps
                .iter()
                .map(|(_, g)| format!("{g:.2}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    Ok(())
}

fn solve_cmd(path: &Path, gains: &str, reference: Option<&PathBuf>) -> Result<()> {
    let g: Vec<f64> = gains
        .split(',')
        .map(|s| s.trim().parse())
        .collect::<Result<_, _>>()
        .context("gains are r,g,b numbers")?;
    let [r, gr, b] = g[..] else {
        bail!("give three gains")
    };
    let m = Ti3::read(path)?;
    let refm = reference.map(|p| Ti3::read(p)).transpose()?;
    let s = solve::white_solve(&m, [r, gr, b], 2.0, refm.as_ref())?;
    println!(
        "gains {r:.0}/{gr:.0}/{b:.0}  white {:.0} cd/m2  xy {:.4},{:.4}  du'v' {:.4}  gamma {:.2}  -> next {}/{}/{}",
        s.lum, s.x, s.y, s.duv, s.gamma, s.next[0], s.next[1], s.next[2]
    );
    Ok(())
}

#[derive(serde::Deserialize)]
struct DemoFile {
    screen: Vec<DemoScreen>,
}

#[derive(serde::Deserialize)]
struct DemoScreen {
    file: String,
    name: String,
    target: String,
    before: Option<String>,
    after: Option<String>,
    profile: Option<String>,
    #[serde(default)]
    changes: Vec<monitor_calibrator::report::Change>,
    #[serde(default)]
    notes: Vec<String>,
    /// The brightness actually aimed at, when it was not the target's (matched to another screen).
    goal_nits: Option<f64>,
    /// How the before was taken, when it was not the kit's own hang-step reading.
    before_note: Option<String>,
}

/// One report per screen of `data/demo/demo.toml`, plus a before-only check of each.
fn report_demo(out: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    for (name, html) in demo_pages()? {
        let p = out.join(name);
        std::fs::write(&p, html)?;
        println!("{}", p.display());
    }
    Ok(())
}

/// The demo reports as (file name, page), drawn in memory.
fn demo_pages() -> Result<Vec<(String, String)>> {
    let dir = paths::data_dir().join("demo");
    let demo: DemoFile = toml::from_str(&std::fs::read_to_string(dir.join("demo.toml"))?)?;
    let targets = monitor_calibrator::data::targets()?;
    let mut pages = vec![];
    for s in demo.screen {
        let t = targets
            .get(&s.target)
            .with_context(|| format!("no target {} in targets.toml", s.target))?;
        let read = |f: &Option<String>| {
            f.as_ref()
                .map(|f| analyse::analyse(&Ti3::read(&dir.join(f))?))
                .transpose()
        };
        let (before, after) = (read(&s.before)?, read(&s.after)?);
        let mut aim = monitor_calibrator::verdict::AimSpec::from_target(t);
        if s.goal_nits.is_some() {
            aim.nits = s.goal_nits;
        }
        let words = format!(
            "{} goal: white D65, {} {}, {}",
            t.title,
            match t.curve.as_str() {
                "bt1886" => "BT.1886 curve",
                "srgb" => "sRGB curve",
                _ => "gamma",
            },
            t.gamma.map_or(String::new(), |g| format!("{g:.1}")),
            aim.nits
                .map_or("the screen's own brightness".into(), |n| format!(
                    "{n:.1} cd/m2"
                ))
        );
        let one = |before: Option<analyse::Analysis>,
                   after: Option<analyse::Analysis>,
                   changes: Vec<monitor_calibrator::report::Change>,
                   profile: Option<String>,
                   notes: Vec<String>| Assessment {
            created: "1 Dec 2026".into(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            displays: vec![DisplayResult {
                monitor_id: results::safe_name(&s.file),
                name: s.name.clone(),
                target: words.clone(),
                before,
                after,
                changes,
                matched_to: None,
                notes,
                drift: None,
                goal_xy: None,
                validation: None,
                evenness: None,
                meter: None,
                observer: None,
                correction: None,
                gamut_chart: true,
                aim: Some(aim.clone()),
                profile,
                before_note: s.before_note.clone(),
            }],
        };
        let has_after = after.is_some();
        let full = one(
            before.clone(),
            after,
            s.changes.clone(),
            s.profile.clone(),
            s.notes.clone(),
        );
        pages.push((
            format!("{}.html", s.file),
            monitor_calibrator::report::render(&full),
        ));
        if !has_after {
            continue;
        }
        let check = one(before, None, vec![], None, vec![]);
        pages.push((
            format!("{}-check.html", s.file),
            monitor_calibrator::report::render(&check),
        ));
    }
    Ok(pages)
}

/// The committed demo reports must be what `report-demo` draws now, and `docs/screens/report/manifest.json` (written by
/// `scripts/report-pictures.mjs`) must name the same files' SHA-256, so neither a report nor its pictures go stale.
/// The pages are compared in memory: nothing is written.
fn report_demo_check(out: &std::path::Path) -> Result<()> {
    use sha2::Digest as _;
    let manifest: std::collections::BTreeMap<String, String> =
        std::fs::read_to_string(Path::new("docs/screens/report/manifest.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
    let mut stale = vec![];
    for (name, html) in demo_pages()? {
        let hash: String = sha2::Sha256::digest(html.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if std::fs::read(out.join(&name)).ok().as_deref() != Some(html.as_bytes()) {
            stale.push(format!("{name}: run `report-demo`"));
        } else if manifest.get(&name) != Some(&hash) {
            stale.push(format!(
                "{name}: its pictures are older; run `npx -y -p playwright@1.65.1 node scripts/report-pictures.mjs`"
            ));
        }
    }
    if !stale.is_empty() {
        bail!(
            "the demo reports or their pictures are stale:\n{}",
            stale.join("\n")
        );
    }
    println!("the demo reports and their pictures match their inputs");
    Ok(())
}

fn report_cmd(
    out: PathBuf,
    after: Option<PathBuf>,
    before: Option<PathBuf>,
    name: String,
    target: String,
) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    let dir = RunDir { path: out };
    let assessment = if after.is_none() && before.is_none() {
        results::load_assessment(&dir.file("assessment.json"))?
    } else {
        let read = |p: Option<PathBuf>| p.map(|p| analyse::analyse(&Ti3::read(&p)?)).transpose();
        Assessment {
            created: results::timestamp(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            displays: vec![DisplayResult {
                monitor_id: results::safe_name(&name),
                name,
                target,
                before: read(before)?,
                after: read(after)?,
                changes: vec![],
                matched_to: None,
                notes: vec![],
                drift: None,
                goal_xy: None,
                validation: None,
                evenness: None,
                meter: None,
                observer: None,
                correction: None,
                gamut_chart: true,
                aim: None,
                profile: None,
                before_note: None,
            }],
        }
    };
    dir.save_assessment(&assessment)?;
    println!("{}", dir.write_report(&assessment)?.display());
    Ok(())
}

fn gui(
    shot: Option<Vec<String>>,
    size: Option<String>,
    scale: Option<f32>,
    theme: Option<String>,
    measure_settings: Option<usize>,
) -> Result<()> {
    let size = size.and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some([w.parse().ok()?, h.parse().ok()?])
    });
    let shot = shot.and_then(|v| Some((v.first()?.clone(), PathBuf::from(v.get(1)?))));
    // Started by double-click, the window should not keep a text console behind it.
    #[cfg(windows)]
    if shot.is_none() && measure_settings.is_none() {
        // SAFETY: plain call; it only detaches this process from its console.
        let _ = unsafe { windows::Win32::System::Console::FreeConsole() };
    }
    monitor_calibrator::app::run(monitor_calibrator::app::Options {
        shot,
        size,
        scale,
        theme,
        measure_settings,
    })
}

fn main() -> Result<()> {
    match Cli::parse().cmd.unwrap_or(Cmd::Gui {
        shot: None,
        size: None,
        scale: None,
        theme: None,
        measure_settings: None,
    }) {
        Cmd::Gui {
            shot,
            size,
            scale,
            theme,
            measure_settings,
        } => gui(shot, size, scale, theme, measure_settings),
        Cmd::DdcSweep { display } => {
            let displays = display::list()?;
            let d = pick(&displays, display)?;
            let found = monitor_calibrator::persist::sweep(d);
            println!("display {display}: {} codes answered", found.len());
            for (code, (cur, max)) in found {
                println!("{code:02X}: cur={cur} max={max}");
            }
            Ok(())
        }
        Cmd::FlowCheck => flow_check(),
        Cmd::ProgressReplay { log } => progress_replay(&log),
        Cmd::EnableLoader => enable_loader(),
        Cmd::Library => library_check(),
        Cmd::ProfileTitle { profile, title } => {
            profile::set_description(&profile, &title)?;
            println!("title written to {}", profile.display());
            Ok(())
        }
        Cmd::Changes { display } => changes_cmd(display),
        Cmd::Observers => extras_cli::observers(),
        Cmd::References {
            observer,
            correction,
        } => extras_cli::references(&observer, &correction),
        Cmd::Validate {
            ti3,
            curve,
            gamma,
            white,
            nits,
            observer,
        } => extras_cli::validate_cmd(&ti3, &curve, gamma, white.as_deref(), nits, &observer),
        Cmd::Evenness { grid, readings } => {
            extras_cli::evenness(grid.as_deref(), readings.as_deref())
        }
        Cmd::Reminders => extras_cli::reminders(),
        Cmd::Ambient { lux, computer } => {
            monitor_calibrator::ambient::describe(lux, computer.as_deref())
        }
        Cmd::CheckSetup => comfort_cli::check_setup(),
        Cmd::Persist => persist_cli::show(),
        Cmd::StartupCheck { at_sign_in, apply } => persist_cli::startup_check(at_sign_in, apply),
        Cmd::PowerTest { half, how } => match half.as_str() {
            "before" => persist_cli::power_test_cmd(false, &how),
            "after" => persist_cli::power_test_cmd(true, &how),
            _ => bail!("say `before` or `after`"),
        },
        Cmd::Gamut { ti3 } => comfort_cli::gamut(&ti3),
        Cmd::TvGuide { model, json } => {
            monitor_calibrator::tv_cli::tv_guide(model.as_deref(), json)
        }
        Cmd::TvPatterns { out, size, video } => {
            monitor_calibrator::tv_cli::tv_patterns(&out, size.as_deref(), video)
        }
        Cmd::TvWb {
            xy,
            nits,
            ire,
            white,
            black,
            gamma,
            menu,
        } => monitor_calibrator::tv_cli::tv_wb(&xy, nits, ire, white, black, gamma, &menu),
        Cmd::TvRange { readings } => monitor_calibrator::tv_cli::tv_range(&readings),
        Cmd::TvPlan {
            brand,
            work,
            set,
            ignore,
            put_back,
            tools,
        } => monitor_calibrator::tv_cli::tv_plan(&brand, &work, &set, &ignore, put_back, tools),
        Cmd::TvGuard => monitor_calibrator::tv_cli::tv_guard(),
        Cmd::SignalDevices => monitor_calibrator::signal_cli::devices(),
        Cmd::SignalWedge { out } => monitor_calibrator::signal_cli::wedge(&out),
        Cmd::SignalAnalyse {
            raw,
            size,
            format,
            synthetic,
        } => monitor_calibrator::signal_cli::analyse(
            raw.as_deref(),
            &size,
            &format,
            synthetic.as_deref(),
        ),
        Cmd::SignalCapture { device } => monitor_calibrator::signal_cli::capture(&device),
        Cmd::TvCleanup { brand } => monitor_calibrator::tv_cli::tv_cleanup(brand.as_deref()),
        Cmd::SmallCheck { inches, model } => {
            monitor_calibrator::tv_cli::small_check(inches, model.as_deref())
        }
        Cmd::HdrInfo => monitor_calibrator::hdr_cli::info(),
        Cmd::HdrPlan => monitor_calibrator::hdr_cli::plan(),
        Cmd::HdrAnalyse {
            readings,
            meter_max,
        } => monitor_calibrator::hdr_cli::analyse(&readings, meter_max),
        Cmd::HdrProfile {
            readings,
            name,
            out,
        } => monitor_calibrator::hdr_cli::write_profile(&readings, &name, &out),
        Cmd::HdrWindow {
            x,
            y,
            width,
            height,
            nits,
            seconds,
        } => monitor_calibrator::hdr_cli::window((x, y, width, height), nits, seconds),
        Cmd::LutOptions => monitor_calibrator::output_cli::lut_options(),
        Cmd::Lut {
            profile,
            name,
            preset,
            input,
            curve,
            range,
            format,
            size,
            cal,
            baked,
            out,
            work,
        } => monitor_calibrator::output_cli::lut(monitor_calibrator::output_cli::LutArgs {
            profile,
            name,
            preset,
            input,
            curve,
            range,
            format,
            size,
            cal,
            baked,
            out,
            work,
        }),
        Cmd::AppleFineTune { xy, nits, computer } => comfort_cli::apple(&xy, nits, &computer),
        Cmd::DayNight => comfort_cli::day_night(),
        Cmd::SwitchProfile {
            slot,
            display,
            apply,
        } => comfort_cli::switch_profile(&slot, display, apply),
        Cmd::MeterCheck { library, xy, nits } => extras_cli::meter_check(&library, &xy, nits),
        Cmd::FineTune {
            base,
            du,
            dv,
            gains,
            nits,
            other_nits,
            gamma,
            primaries,
        } => extras_cli::fine_tune(
            &base,
            du,
            dv,
            gains,
            nits,
            other_nits,
            gamma,
            primaries.as_deref(),
        ),
        Cmd::Detect { json } => detect(json),
        Cmd::DdcRead {
            display,
            codes,
            caps,
        } => ddc_read(display, codes, caps),
        Cmd::DdcWrite {
            code,
            value,
            display,
            apply,
        } => ddc_write(&code, value, display, apply),
        Cmd::DdcCheck { code, value, caps } => ddc_check(&code, value, caps),
        Cmd::ArgyllList => argyll_list(),
        Cmd::PrepareStick {
            dest,
            cache,
            only,
            win_exe,
            mac_app,
            linux_bin,
        } => {
            let source = paths::stick_root();
            let stick = dest.unwrap_or_else(|| source.clone());
            let cache = cache.unwrap_or_else(|| source.join("tools").join("downloads"));
            let log = &mut |l: &str| println!("{l}");
            prepare::prepare(&stick, &cache, only.as_deref(), log)?;
            let release = source.join("target/release/monitor-calibrator.exe");
            let win_exe = win_exe.or_else(|| release.is_file().then_some(release));
            prepare::lay_out(
                &source,
                &stick,
                &prepare::StickParts {
                    win_exe: win_exe.as_deref(),
                    mac_app: mac_app.as_deref(),
                    linux_bin: linux_bin.as_deref(),
                },
                log,
            )
        }
        Cmd::InstallStatus => {
            let st = monitor_calibrator::install::status();
            println!("mode: {:?}", st.mode);
            println!("installed: {}", st.installed);
            println!("app path: {}", st.app_path.display());
            println!("data folder: {}", st.install_dir.display());
            println!(
                "launcher: {} ({})",
                st.launcher_path.display(),
                if st.launcher_exists {
                    "present"
                } else {
                    "not present"
                }
            );
            println!(
                "sign-in check: {}",
                if st.startup_check_enabled {
                    "on"
                } else {
                    "off"
                }
            );
            if let Some(on) = st.win_loader_on {
                println!(
                    "Windows calibration loader: {}",
                    if on { "on" } else { "off" }
                );
            }
            Ok(())
        }
        Cmd::Install {
            no_launcher,
            no_copy_displays,
            startup_check,
        } => {
            let opts = monitor_calibrator::install::InstallOptions {
                create_launcher: !no_launcher,
                copy_displays: !no_copy_displays,
                startup_check,
            };
            let rep = monitor_calibrator::install::install(&opts, &mut |l| println!("{l}"))?;
            println!("installed to {}", rep.app_path.display());
            Ok(())
        }
        Cmd::Uninstall { remove_data } => {
            let rep =
                monitor_calibrator::install::uninstall(remove_data, &mut |l| println!("{l}"))?;
            if rep.kept_displays {
                println!("uninstalled (saved Displays/ folder was kept)");
            } else {
                println!("uninstalled");
            }
            Ok(())
        }
        Cmd::PaletteCheck { ti3, lux, xy } => {
            let cfg = monitor_calibrator::palette::load()?;
            if let Some(l) = lux {
                let xy_val = match xy {
                    Some(s) => {
                        let (a, b) = s
                            .split_once(',')
                            .context("give --xy as \"x,y\", for example 0.3457,0.3585")?;
                        Some([a.trim().parse::<f64>()?, b.trim().parse::<f64>()?])
                    }
                    None => None,
                };
                let adv = monitor_calibrator::palette::viewing_light_advice(&cfg, l, xy_val);
                println!(
                    "viewing light: {:.0} lux{} -> suggested paper white {:.0} cd/m2 ({})",
                    adv.lux,
                    adv.cct_k
                        .map(|k| format!(" ({k:.0} K)"))
                        .unwrap_or_default(),
                    adv.recommended_nits,
                    adv.illuminant
                );
                if let Some(w) = adv.warning {
                    println!("! {w}");
                }
            }
            if let Some(path) = ti3 {
                let data = Ti3::read(&path)?;
                let rep = monitor_calibrator::palette::evaluate_ti3(&cfg, &data)?;
                println!(
                    "ColorChecker 24 ({}): avg {:.2} dE00, max {:.2} dE00, skin {:.2} dE00, neutral {:.2} dE00 ({:.1} cd/m2)",
                    rep.verdict.label(),
                    rep.avg_de,
                    rep.max_de,
                    rep.skin_avg_de,
                    rep.neutral_avg_de,
                    rep.white_nits
                );
                for p in &rep.patches {
                    println!(
                        "  {:>2}. {:<14} [{:>3},{:>3},{:>3}]  dE00={:.2}",
                        p.id,
                        p.name,
                        p.target_srgb[0],
                        p.target_srgb[1],
                        p.target_srgb[2],
                        p.de2000
                    );
                }
            } else if lux.is_none() {
                println!("ColorChecker Classic ({} patches):", cfg.patch.len());
                for p in &cfg.patch {
                    println!(
                        "  {:>2}. {:<14} ({:<7}) sRGB {:>3},{:>3},{:>3}",
                        p.id, p.name, p.group, p.srgb[0], p.srgb[1], p.srgb[2]
                    );
                }
            }
            Ok(())
        }
        Cmd::PackageMacApp { out, bins } => {
            let app = prepare::package_mac_app(&paths::stick_root(), &out, &bins, &mut |l| {
                println!("{l}")
            })?;
            println!("{}", app.display());
            Ok(())
        }
        Cmd::Analyse { ti3, json } => analyse_cmd(&ti3, json),
        Cmd::Solve {
            ti3,
            gains,
            reference,
        } => solve_cmd(&ti3, &gains, reference.as_ref()),
        Cmd::Report {
            out,
            after,
            before,
            name,
            target,
        } => report_cmd(out, after, before, name, target),
        Cmd::ReportDemo { out, check } => {
            if check {
                report_demo_check(&out)
            } else {
                report_demo(&out)
            }
        }
        Cmd::CheckScreen {
            display,
            target,
            out,
        } => monitor_calibrator::check_cli::check_screen(display, &target, &out),
        Cmd::LoaderState => {
            println!(
                "{}",
                match loader::state() {
                    Some(true) => "on",
                    Some(false) => "off",
                    None => "not applicable or unreadable",
                }
            );
            Ok(())
        }
    }
}

/// A made-up session for `flow-check`: two screens, both ticked, both with DDC gain control.
struct CheckCtx(&'static str);

impl monitor_calibrator::flow::FlowContext for CheckCtx {
    fn goal(&self) -> Option<&str> {
        Some(self.0)
    }
    fn work_displays(&self) -> Vec<usize> {
        vec![0, 1]
    }
    fn all_displays(&self) -> Vec<usize> {
        vec![0, 1]
    }
    fn condition(&self, _: &str, _: usize) -> bool {
        true
    }
}

fn flow_check() -> Result<()> {
    let flow = monitor_calibrator::flow::Flow::new(data::flow_steps()?);
    let texts = data::Texts::load()?;
    let mut missing = 0;
    for goal in ["accurate", "match", "best", "tv"] {
        let list = flow.list(&CheckCtx(goal));
        println!(
            "{goal}: {} steps: {}",
            list.len(),
            list.iter()
                .map(|p| match p.display {
                    Some(d) => format!("{}#{}", p.step, d + 1),
                    None => p.step.clone(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        );
        for p in &list {
            for key in [format!("{}_step", p.step), format!("{}_title", p.step)] {
                if !texts.has(&key) {
                    println!("  missing text: {key}");
                    missing += 1;
                }
            }
        }
    }
    if missing > 0 {
        bail!("{missing} texts missing from data/ui/en.toml");
    }
    println!("every step has its words");
    Ok(())
}

/// Feed a saved dispcal log through the progress parser and print each stage change and the end state.
fn progress_replay(log: &Path) -> Result<()> {
    let pipe = data::Pipeline::load()?;
    let text =
        std::fs::read_to_string(log).with_context(|| format!("cannot read {}", log.display()))?;
    let mut tr =
        monitor_calibrator::progress::Tracker::new(&pipe.stage, pipe.expected_measurements);
    let mut last = String::new();
    let mut end = None;
    for line in text.lines() {
        if let Some(p) = tr.feed(line) {
            if p.stage != last {
                println!(
                    "at {:>3} readings ({:>3.0}%): stage {}",
                    p.readings,
                    p.fraction * 100.0,
                    p.stage
                );
                last.clone_from(&p.stage);
            }
            end = Some(p);
        }
    }
    let end = end.context("the log held no progress lines")?;
    println!(
        "end: {} readings, {:.0}%, note: {}",
        end.readings,
        end.fraction * 100.0,
        end.note
    );
    Ok(())
}
