//! Commands `persist`, `startup-check` (`--apply` puts back through the engine) and `power-test` (reads, and writes
//! only `Displays/persist.json`).

use crate::{
    changes::Keeper,
    data::{self, MonitorFile},
    ddc::Caps,
    display::Display,
    drift::MonitorState,
    jobs::{self, Fix, GainRules, Unit},
    naming::{DisplayDirs, Naming},
    persist::{self, Store, Verdict},
    power_test::{self, Kind, Phase},
    setup_check::{self, Curves, Screen},
};
use anyhow::{Context, Result};

/// Whether the save command is wanted for this screen's monitor: the same answer the window gives
/// (`persist::resolve`), so the command line sends the save exactly when the window would.
pub fn save_wanted(d: &Display, monitors: &[MonitorFile], caps: Option<&Caps>) -> bool {
    let Ok(cfg) = persist::config() else {
        return false;
    };
    let m = data::monitor_for(monitors, d);
    let key = Naming::load().screen_key(d);
    persist::resolve(
        &cfg,
        d,
        m.map_or("", |m| m.brand.as_str()),
        m.map(|m| &m.persist),
        caps.map(Caps::lists_save),
        Store::load().get(&key),
    )
    .ddc_save
}

fn how_words(keeper: Keeper) -> &'static str {
    match keeper {
        Keeper::Monitor => "kept by the monitor",
        Keeper::Computer => "kept by this computer",
        Keeper::Unknown => "",
    }
}

/// `persist`: how each connected screen's monitor keeps its settings, and where that comes from.
pub fn show() -> Result<()> {
    let cfg = persist::config()?;
    let store = Store::load();
    for s in setup_check::connected_screens()? {
        let r = persist::resolve(
            &cfg,
            &s.display,
            &s.brand,
            Some(&s.persist),
            None,
            store.get(&s.key),
        );
        println!("{}", s.name);
        println!(
            "  screen key: {} (found by this, never by display number)",
            s.key
        );
        println!(
            "  brand entry: {}",
            if r.brand.is_empty() {
                "none (generic)"
            } else {
                &r.brand
            }
        );
        println!("  strategies: {}", r.strategies.join(", "));
        println!(
            "  save command after the kit's changes: {}{}",
            if r.ddc_save { "yes" } else { "no" },
            if r.ddc_save {
                " (when the monitor lists it)"
            } else {
                ""
            }
        );
        for src in &r.sources {
            println!("  from: {src}");
        }
        if r.guess {
            println!("  (a guess: nobody has checked it on this brand yet)");
        }
        if let Some(a) = &r.vendor_app {
            println!("  the brand's own program: {a}");
        }
        if !r.kept_by_monitor.is_empty() {
            println!(
                "  kept by the monitor itself: {}",
                r.kept_by_monitor.join(", ")
            );
        }
        match store.get(&s.key) {
            Some(l) if l.tested.is_some() => println!(
                "  last power test: {} ({}), forgets: {}, held: {}",
                l.tested.as_deref().unwrap_or(""),
                l.how.as_deref().unwrap_or("?"),
                l.forgets,
                l.worked.as_deref().unwrap_or("nothing found")
            ),
            _ => println!("  last power test: none"),
        }
        if store.get(&s.key).is_some_and(|l| l.pending.is_some()) {
            println!("  a power test is waiting for its second half");
        }
    }
    println!(
        "put my settings back when I sign in: {}",
        if store.sign_in_restore { "on" } else { "off" }
    );
    Ok(())
}

/// A unit for the engine from a screen of the check (the command line's card is printed, and `--apply` confirms it).
fn unit_for(s: &Screen, monitors: &[MonitorFile], dirs: DisplayDirs, caps: Option<&Caps>) -> Unit {
    let m = data::monitor_for(monitors, &s.display);
    Unit {
        idx: 0,
        display: s.display.clone(),
        argyll_no: s.argyll_no.unwrap_or(0),
        instrument: 1,
        ccss: None,
        observer: None,
        run_dir: std::path::PathBuf::new(),
        // The start-up put-back writes by itself: a verified-only monitor gets only its verified codes.
        allowed: data::write_codes_for(m, caps.map(|c| c.raw.as_str())),
        caps: caps.cloned(),
        save: save_wanted(&s.display, monitors, caps),
        gains: GainRules::default(),
        ctx: jobs::Ctx {
            name: s.name.clone(),
            key: s.display.monitor_id(),
            dirs: Some(dirs),
            session: format!(
                "command line {}",
                chrono::Local::now().format("%Y-%m-%d %H.%M")
            ),
            target: String::new(),
            gate: jobs::Gate::Printed,
            tone_note: None,
            place: jobs::Place::default(),
        },
    }
}

/// `startup-check`: what the window looks at when it opens (every screen against what the kit last left on it). With
/// `--apply` it also puts back what drifted, one card per screen (printed, and `--apply` is its confirm button).
/// `--at-sign-in` is what a sign-in entry would run: it does nothing at all unless the person turned
/// "Put my settings back when I sign in" on, and it never changes a refresh rate.
pub fn startup_check(at_sign_in: bool, apply: bool) -> Result<()> {
    let store = Store::load();
    if at_sign_in && !store.sign_in_restore {
        println!("\"Put my settings back when I sign in\" is off, so nothing was done.");
        return Ok(());
    }
    let cfg = setup_check::config()?;
    let screens = setup_check::connected_screens()?;
    let rep = setup_check::check(&cfg, &screens);
    let (monitors, _) = data::monitors().unwrap_or_default();
    let nm = Naming::load();
    let mut found = false;
    for (s, row) in screens.iter().zip(&rep.screens) {
        println!("{}", row.name);
        match &row.monitor {
            MonitorState::BuiltIn => {
                println!("  monitor settings: a built-in screen has none to compare")
            }
            MonitorState::NothingSaved => {
                println!("  monitor settings: the kit has not changed this monitor yet")
            }
            MonitorState::Unreadable(why) => println!("  monitor settings: cannot be read ({why})"),
            MonitorState::Same(n) => {
                println!("  monitor settings: {n} looked at, all as the kit left them")
            }
            MonitorState::Different(list) => {
                found = true;
                for d in list {
                    println!(
                        "  monitor settings: {} is {} now, the kit left {}{}",
                        d.label,
                        d.now,
                        d.saved,
                        if d.went_back {
                            " (back to how it was before the kit)"
                        } else {
                            ""
                        }
                    );
                }
            }
        }
        println!(
            "  calibration: {}",
            match &row.curves {
                Curves::Loaded(_) => "on the screen".to_string(),
                Curves::NotLoaded => {
                    found = true;
                    "NOT on the screen (the profile is still its own)".to_string()
                }
                Curves::NoCurves => "its profile has no curves".to_string(),
                Curves::Unknown(w) => format!("cannot tell ({w})"),
            }
        );
        if row.refresh_low {
            found = true;
            println!(
                "  refresh: {:.0} Hz, below its best {:.0} Hz",
                row.refresh_hz, row.best_hz
            );
        }
        if row.persist.forgets {
            println!("  this monitor is known to forget its settings (power test)");
        }
        if !apply {
            continue;
        }
        let dirs = DisplayDirs::new(&nm, &row.name);
        let unit = unit_for(s, &monitors, dirs, None);
        if let Some(list) = row.monitor.drifted() {
            let values = list.iter().map(|d| (d.code, d.saved)).collect();
            for l in jobs::apply_fix(&unit, &Fix::PutSettingsBack(values))? {
                println!("  {l}");
            }
        }
        if matches!(row.curves, Curves::NotLoaded) {
            for l in jobs::apply_fix(&unit, &Fix::Curves)? {
                println!("  {l}");
            }
        }
        if row.refresh_low && !at_sign_in {
            for l in jobs::apply_fix(&unit, &Fix::Refresh(row.best_hz.round() as u32))? {
                println!("  {l}");
            }
        }
    }
    println!(
        "{}",
        if found {
            if apply {
                "done"
            } else {
                "something is not as it was left; add --apply to put it back"
            }
        } else {
            "everything is as the kit left it"
        }
    );
    Ok(())
}

/// `power-test before` or `power-test after --how monitor_off|restart`. Reads only; learns into `persist.json`.
pub fn power_test_cmd(after: bool, how: &str) -> Result<()> {
    let screens = setup_check::connected_screens()?;
    let phase = if after {
        Phase::After {
            how: how.to_string(),
        }
    } else {
        Phase::Before
    };
    let done = power_test::run(&screens, phase).context("the power test could not run")?;
    for s in &done.screens {
        println!("{}", s.name);
        match &s.kind {
            Kind::Started {
                settings,
                saved_before,
            } => println!(
                "  {settings} settings read and kept on disk; the monitor was {}",
                match saved_before {
                    Some(true) => "told to keep its settings after the kit's last change",
                    Some(false) => "NOT told to keep its settings after the kit's last change",
                    None => "never changed by the kit",
                }
            ),
            Kind::NothingPending => println!("  no first half was recorded for this screen"),
            Kind::Unreadable(why) => println!("  cannot be read: {why}"),
            Kind::Verdict {
                rows,
                forgets,
                unsaved,
                worked,
                hints,
            } => {
                for r in rows {
                    println!(
                        "  {}: {} (was {}, now {}) {}",
                        r.label,
                        match r.verdict {
                            Verdict::Kept => "kept",
                            Verdict::Lost => "LOST",
                            Verdict::Unknown => "could not be read",
                        },
                        r.before,
                        r.now,
                        how_words(r.kept_by)
                    );
                }
                if *forgets {
                    println!(
                        "  this monitor forgot settings although it had been told to keep them"
                    );
                } else if *unsaved {
                    println!(
                        "  it lost settings it had not been told to keep: send the save, then test again"
                    );
                } else if let Some(w) = worked {
                    println!("  what held: {w}");
                }
                if !hints.is_empty() {
                    println!(
                        "  hint, not proof: other monitor codes that read differently: {hints:02X?}"
                    );
                }
            }
        }
    }
    Ok(())
}
