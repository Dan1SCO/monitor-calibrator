//! Command-line entry: only reads arguments and calls the library. The GUI wizard joins these in a later stage.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use monitor_calibrator::{
    analyse, argyll, data,
    ddc::{self, DEFAULT_READS, Ddc},
    display::{self, Display},
    loader, paths, prechecks, prepare, profile,
    report::{Assessment, DisplayResult},
    results::{self, RunDir},
    solve,
    ti3::Ti3,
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
    /// Show the state of the Windows calibration loader (read-only).
    LoaderState,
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
            Some(m) => println!("   data file: {} ({})", m.name, m.panel_tech),
            None => println!("   data file: none for this model yet"),
        }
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
    let mut ddc = Ddc::open(d)?;
    ddc.load_caps()?;
    let saved = ddc.backup(allowed.as_deref());
    println!("saved current values: {saved:?}");
    ddc.write_checked(code, value, allowed.as_deref())?;
    println!("wrote 0x{code:02X}={value} and read it back");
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
            }],
        }
    };
    dir.save_assessment(&assessment)?;
    println!("{}", dir.write_report(&assessment)?.display());
    Ok(())
}

fn gui(shot: Option<Vec<String>>, size: Option<String>) -> Result<()> {
    let size = size.and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some([w.parse().ok()?, h.parse().ok()?])
    });
    let shot = shot.and_then(|v| Some((v.first()?.clone(), PathBuf::from(v.get(1)?))));
    // Started by double-click, the window should not keep a text console behind it.
    #[cfg(windows)]
    if shot.is_none() {
        // SAFETY: plain call; it only detaches this process from its console.
        let _ = unsafe { windows::Win32::System::Console::FreeConsole() };
    }
    monitor_calibrator::app::run(monitor_calibrator::app::Options { shot, size })
}

fn main() -> Result<()> {
    match Cli::parse().cmd.unwrap_or(Cmd::Gui {
        shot: None,
        size: None,
    }) {
        Cmd::Gui { shot, size } => gui(shot, size),
        Cmd::FlowCheck => flow_check(),
        Cmd::ProgressReplay { log } => progress_replay(&log),
        Cmd::EnableLoader => {
            loader::enable()?;
            println!("Windows calibration loader: on");
            Ok(())
        }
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
                },
                log,
            )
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
    for goal in ["accurate", "match", "best"] {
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
