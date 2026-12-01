//! `check-screen`: "Check this screen" from the command line: reads one screen as it is and writes the report.

use crate::{
    argyll, data, display,
    jobs::{self, GainRules, Unit},
    naming,
    report::{Assessment, DisplayResult},
    results::RunDir,
    verdict::AimSpec,
};
use anyhow::{Context, Result};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

pub fn check_screen(display_no: usize, target: &str, out: &Path) -> Result<()> {
    let displays = display::list()?;
    let d = displays
        .get(display_no.saturating_sub(1))
        .context("no such display (see `detect`)")?
        .clone();
    let listed = argyll::list_displays()?;
    let no =
        argyll::match_display(&listed, &d).context("the colour tools do not list that screen")?;
    let instrument = argyll::list_instruments()?
        .first()
        .map(|i| i.0)
        .context("the colorimeter is not plugged in")?;
    let (monitors, _) = data::monitors()?;
    let panels = data::panel_types()?;
    let ccss = data::ccss_for(data::monitor_for(&monitors, &d), &panels);
    let correction = ccss
        .as_deref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    let name = naming::cli_names(&displays, &monitors, false)[display_no - 1].clone();
    let t = data::targets()?
        .remove(target)
        .with_context(|| format!("no target {target} in targets.toml"))?;
    std::fs::create_dir_all(out)?;
    let unit = Unit {
        idx: 0,
        display: d.clone(),
        argyll_no: no,
        instrument,
        ccss,
        observer: None,
        run_dir: out.to_path_buf(),
        allowed: None,
        caps: None,
        save: false,
        gains: GainRules::default(),
        ctx: jobs::Ctx {
            name: name.clone(),
            key: d.monitor_id(),
            ..Default::default()
        },
    };
    println!(
        "Measuring {name} (colour tools display {no}, correction {}) as it is now. Leave the colorimeter in place.",
        correction.as_deref().unwrap_or("none")
    );
    let emit: jobs::Emit = Arc::new(|_| {});
    let (_, before) = jobs::read_before(&unit, &AtomicBool::new(false), &emit)?;
    println!("{}", before.summary());
    let a = Assessment::now(vec![DisplayResult::as_found(
        &name,
        t.title.clone(),
        before,
        AimSpec::from_target(&t),
        correction,
    )]);
    let dir = RunDir {
        path: out.to_path_buf(),
    };
    dir.save_assessment(&a)?;
    let p = dir.write_report(&a)?;
    println!("report: {}", p.display());
    Ok(())
}
