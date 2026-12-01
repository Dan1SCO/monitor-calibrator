//! The commands of the comfort extras. `check-setup`, `gamut`, `apple-fine-tune`, `ambient` and `day-night` only read;
//! `switch-profile` changes a screen and says what it would do unless `--apply` is given.

use crate::{
    apple, argyll,
    changes::{Class, Plan, Proposal, Rules, Value, WriterSet},
    data, daynight,
    display::{self},
    drift::MonitorState,
    gamut,
    jobs::{self, Fix, GainRules, Unit},
    naming::{self, DisplayDirs, Naming},
    setup_check,
    ti3::Ti3,
};
use anyhow::{Context, Result, bail};
use std::path::Path;

fn xy_pair(s: &str) -> Result<[f64; 2]> {
    let v: Vec<f64> = s
        .split(',')
        .map(|x| x.trim().parse())
        .collect::<Result<_, _>>()
        .context("give two numbers like 0.3127,0.3290")?;
    match v[..] {
        [a, b] => Ok([a, b]),
        _ => bail!("give two numbers like 0.3127,0.3290"),
    }
}

/// `check-setup`.
pub fn check_setup() -> Result<()> {
    let cfg = setup_check::config()?;
    if let Some((bin, how)) = crate::paths::argyll_found() {
        println!("colour tools: {} ({})", bin.display(), how.words());
    }
    let rep = setup_check::check_connected(&cfg)?;
    for s in &rep.screens {
        println!("{}", s.name);
        // Screens are found by this key (the monitor's EDID id), never by the system's display number.
        println!("  screen key: {}", s.key);
        println!(
            "  monitor settings: {}",
            match &s.monitor {
                MonitorState::BuiltIn => "a built-in screen has none to compare".to_string(),
                MonitorState::NothingSaved =>
                    "the kit has not changed this monitor yet".to_string(),
                MonitorState::Unreadable(why) => format!("cannot be read ({why})"),
                MonitorState::Same(n) => format!("{n} looked at, all as the kit left them"),
                MonitorState::Different(list) => list
                    .iter()
                    .map(|d| {
                        format!(
                            "{} is {} now (the kit left {}{})",
                            d.label,
                            d.now,
                            d.saved,
                            if d.went_back {
                                ", how it was before the kit"
                            } else {
                                ""
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
            }
        );
        println!(
            "  keeps its settings by: {}{}",
            s.persist.strategies.join(", "),
            if s.persist.forgets {
                "  (known to forget)"
            } else {
                ""
            }
        );
        println!(
            "  calibration: {}",
            match &s.curves {
                setup_check::Curves::Loaded(p) => format!("loaded (differs {p}%)"),
                setup_check::Curves::NotLoaded => "NOT loaded (lost since it was installed)".into(),
                setup_check::Curves::NoCurves => "the installed profile has no curves".into(),
                setup_check::Curves::Unknown(why) => format!("cannot tell ({why})"),
            }
        );
        println!(
            "  profile: {}",
            s.profile.as_deref().unwrap_or("none of its own")
        );
        println!(
            "  refresh: {:.0} Hz (best {:.0} Hz){}",
            s.refresh_hz,
            s.best_hz,
            if s.refresh_low { "  BELOW BEST" } else { "" }
        );
        if s.no_op_chip {
            println!("  this chip does not load curves reliably: a read-back is not proof");
        }
    }
    println!(
        "loader: {}",
        match rep.loader {
            Some(true) => "on",
            Some(false) => "OFF",
            None => "not applicable or unreadable",
        }
    );
    for (id, m) in &rep.mac {
        println!("mac {id}: {m:?}");
    }
    for r in &rep.mac_reminders {
        println!("mac {r}: cannot be read, check it by hand");
    }
    println!(
        "{}",
        if rep.all_good() {
            "nothing needs attention"
        } else {
            "something needs attention"
        }
    );
    Ok(())
}

/// `gamut`.
pub fn gamut(ti3: &Path) -> Result<()> {
    let a = crate::analyse::analyse(&Ti3::read(ti3)?)?;
    let prim = a
        .primaries
        .context("this file has no red, green and blue readings")?;
    let cfg = gamut::config()?;
    for c in gamut::coverage(&cfg, prim) {
        println!(
            "{}: covers {:.1}% of it, screen triangle is {:.1}% of its size (u'v')",
            c.label, c.covered_pct, c.size_pct
        );
    }
    Ok(())
}

/// `apple-fine-tune`.
pub fn apple(xy: &str, nits: f64, computer: &str) -> Result<()> {
    let cfg = apple::config()?;
    let xy = xy_pair(xy)?;
    let has = cfg.fine_tune.has(computer, computer);
    println!(
        "{computer}: {}",
        if has {
            "has Fine-Tune Calibration"
        } else {
            "has no Fine-Tune Calibration"
        }
    );
    let [x, y, l] = cfg.fine_tune.numbers(xy, nits);
    println!("type: x {x}  y {y}  luminance {l} cd/m2");
    Ok(())
}

/// `day-night`.
pub fn day_night() -> Result<()> {
    let cfg = daynight::config()?;
    let (monitors, _) = data::monitors()?;
    let nm = Naming::load();
    let displays = display::list()?;
    let names = naming::cli_names(&displays, &monitors, false);
    for (i, name) in names.iter().enumerate() {
        println!("{} {name}", i + 1);
        let dirs = DisplayDirs::new(&nm, name);
        let have = cfg.load(&dirs);
        for s in &cfg.slot {
            match have.0.get(&s.id) {
                Some(f) => println!("  {}: {f}", s.id),
                None => println!("  {}: nothing saved yet", s.id),
            }
        }
    }
    Ok(())
}

/// `switch-profile`.
pub fn switch_profile(slot: &str, display_no: usize, apply: bool) -> Result<()> {
    let cfg = daynight::config()?;
    if !cfg.slot.iter().any(|s| s.id == slot) {
        bail!(
            "the slots are {}",
            cfg.slot
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>()
                .join(" and ")
        );
    }
    let displays = display::list()?;
    let d = displays
        .get(display_no.saturating_sub(1))
        .context("no such display (see `detect`)")?
        .clone();
    let listed = argyll::list_displays()?;
    let no =
        argyll::match_display(&listed, &d).context("the colour tools do not list that screen")?;
    let (monitors, _) = data::monitors()?;
    let names = naming::cli_names(&displays, &monitors, apply);
    let name = names[display_no - 1].clone();
    let dirs = DisplayDirs::new(&Naming::load(), &name);
    let path = cfg
        .profile_of(&dirs, slot)
        .with_context(|| format!("{name} has no {slot} profile saved yet"))?;
    let unit = Unit {
        idx: 0,
        display: d.clone(),
        argyll_no: no,
        instrument: 1,
        ccss: None,
        observer: None,
        run_dir: std::path::PathBuf::new(),
        allowed: None,
        caps: None,
        // Switching a profile touches no monitor setting, so there is nothing to tell the monitor to keep.
        save: false,
        gains: GainRules::default(),
        ctx: jobs::Ctx {
            name: name.clone(),
            key: d.monitor_id(),
            dirs: Some(dirs),
            session: format!(
                "command line {}",
                chrono::Local::now().format("%Y-%m-%d %H.%M")
            ),
            target: String::new(),
            // `--apply` is the confirm button of the card the command prints.
            gate: jobs::Gate::Printed,
            tone_note: None,
            place: jobs::Place::default(),
        },
    };
    if !apply {
        // The plan only: what the engine would check and what it would change.
        let rules = Rules::load();
        let mut set = WriterSet::new().with(crate::writers::ProfileWriter {
            display: d,
            argyll_no: Some(no),
            sdr_guard: None,
            notes: Vec::new(),
        });
        let plan = Plan::build(
            &rules,
            &mut set,
            "switch the profile",
            &unit.device(),
            vec![Proposal::set(
                Class::OsProfile,
                "profile_switch",
                "Colour profile",
                Value::Text(path.display().to_string()),
            )],
        );
        for r in &plan.rows {
            match &r.refused {
                Some(why) => println!("refused: {why}"),
                None => println!(
                    "{name}: colour profile {:?} -> {:?}",
                    r.before, r.proposal.after
                ),
            }
        }
        if plan.rows.is_empty() {
            println!("{name} already uses it; nothing to change");
        }
        println!("add --apply to do it");
        return Ok(());
    }
    for l in jobs::apply_fix(&unit, &Fix::Switch(path))? {
        println!("{l}");
    }
    Ok(())
}
