//! The read-only commands for the extras (saved references, observers, PASS or FAIL, evenness, by-eye fine-tune,
//! reminders, colorimeter self-check). They print what the program would decide from numbers given or files on the
//! stick; none of them measures or changes anything.

use crate::{
    analyse,
    argyll::Curve,
    finetune::{self, Nudge},
    history, observer, references, solve,
    ti3::Ti3,
    uniformity, validate,
};
use anyhow::{Context, Result, bail};
use std::path::Path;

fn pair(s: &str) -> Result<[f64; 2]> {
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

pub fn curve_from(kind: &str, gamma: f64) -> Result<Curve> {
    Ok(match kind {
        "power" => Curve::Power(gamma),
        "bt1886" => Curve::Bt1886(gamma),
        "srgb" => Curve::Srgb,
        other => bail!("the curve is power, bt1886 or srgb, not {other}"),
    })
}

/// `observers`: the observers, and what each does with each kind of correction file.
pub fn observers() -> Result<()> {
    let obs = observer::load()?;
    println!("default: {}", obs.default);
    for o in &obs.observer {
        println!(
            "{}  [{}]{}{}",
            o.id,
            o.label,
            if o.experimental { "  experimental" } else { "" },
            if o.measurable {
                ""
            } else {
                "  cannot be measured here"
            }
        );
        for (name, kind) in [
            ("no correction", observer::CorrectionKind::None),
            ("CCSS", observer::CorrectionKind::Ccss),
            ("CCMX", observer::CorrectionKind::Ccmx),
        ] {
            match obs.argyll_flag(&o.id, kind) {
                Ok(Some(f)) => println!("    {name}: -Q {f}"),
                Ok(None) => println!("    {name}: no -Q (the colorimeter's own)"),
                Err(e) => println!("    {name}: refused ({e})"),
            }
        }
    }
    println!(
        "1931_2 vs 2015_2 comparable: {}; 1931_2 vs apple_cmf_2026 comparable: {}",
        obs.comparable("1931_2", "2015_2"),
        obs.comparable("1931_2", "apple_cmf_2026")
    );
    Ok(())
}

/// `references`: the kit's and the person's saved references, and what each costs against a given observer.
pub fn references(observer_id: &str, correction: &str) -> Result<()> {
    let obs = observer::load()?;
    let all = references::load_all();
    if all.is_empty() {
        println!("no references");
    }
    for r in &all {
        println!(
            "{}{}: white {:.4},{:.4}  {:.1} cd/m2  {}  observer {}  correction {}  measured {} on {}",
            r.name,
            if r.saved { " (saved on the stick)" } else { "" },
            r.white_xy[0],
            r.white_xy[1],
            r.nits,
            match (r.curve.as_str(), r.gamma) {
                ("bt1886", Some(g)) => format!("BT.1886 {g}"),
                ("srgb", _) => "sRGB".into(),
                (_, Some(g)) => format!("gamma {g}"),
                _ => "gamma 2.2".into(),
            },
            r.observer,
            r.correction_label(),
            r.measured,
            r.computer
        );
        let l = r.limits(&obs, observer_id, correction);
        if l.is_empty() {
            println!("    comparable with observer {observer_id} and {correction}");
        }
        for x in l {
            println!(
                "    {}{}",
                x.key(),
                if x.blocks() { " (cannot be used)" } else { "" }
            );
        }
    }
    Ok(())
}

/// `validate`: PASS or FAIL of a measurement against a target.
pub fn validate_cmd(
    ti3: &Path,
    curve: &str,
    gamma: f64,
    white: Option<&str>,
    nits: Option<f64>,
    observer_id: &str,
) -> Result<()> {
    let t = Ti3::read(ti3)?;
    let a = analyse::analyse(&t)?;
    let curve = curve_from(curve, gamma)?;
    let white_xy = white.map_or(Ok(solve::D65_XY), pair)?;
    let limits = validate::limits()?;
    let obs = observer::load()?;
    let v = validate::validate(
        &limits,
        &a,
        &validate::Aim {
            white_xy,
            curve: &curve,
            nits,
            photometric: obs.photometric(observer_id),
            reference_range: None,
        },
    );
    println!(
        "{}: white {:.0} cd/m2 xy {:.4},{:.4}  black {:.3}  gamma average {:.2}",
        ti3.display(),
        a.white_nits,
        a.white_xy[0],
        a.white_xy[1],
        a.black_nits,
        a.gamma_avg
    );
    println!(
        "tone error as a gamma gap (for the verdict): {:.3}",
        validate::gamma_error(&a, &curve)
    );
    for c in &v.checks {
        println!(
            "  {:<11} {:>8.4}  limit {:>7.4}  {}",
            c.id,
            c.value,
            c.limit,
            if c.pass { "pass" } else { "FAIL" }
        );
    }
    println!("{}", if v.pass { "PASS" } else { "FAIL" });
    Ok(())
}

/// `evenness`: the points of a grid, the dispread positions, and (with a readings file) the colour-coded result.
pub fn evenness(grid: Option<&str>, readings: Option<&Path>) -> Result<()> {
    let cfg = uniformity::config()?;
    let key = grid.unwrap_or(&cfg.default_grid);
    let g = cfg
        .grid
        .get(key)
        .with_context(|| format!("no grid called {key}"))?;
    let pts = uniformity::points(g.size, cfg.reach);
    println!(
        "{key}: {} points, about {} minutes; patch scale {}; levels {:?}",
        pts.len(),
        g.minutes,
        cfg.patch_scale,
        cfg.levels
    );
    for p in &pts {
        println!(
            "  row {} column {}: dispread -P {:.3},{:.3},{}",
            p.row + 1,
            p.col + 1,
            p.ho,
            p.vo,
            cfg.patch_scale
        );
    }
    if let Some(f) = readings {
        let text =
            std::fs::read_to_string(f).with_context(|| format!("cannot read {}", f.display()))?;
        let rs: Vec<uniformity::Reading> = serde_json::from_str(&text)
            .context("the file is a list of {\"white\":[X,Y,Z],\"grey\":[X,Y,Z]}, row by row")?;
        let s = uniformity::analyse(&cfg, g.size, &rs)?;
        for r in 0..s.size {
            let row: Vec<String> = (0..s.size)
                .map(|c| {
                    let p = &s.points[r * s.size + c];
                    format!(
                        "{:>+6.1}%/{:.4} {}",
                        if p.white_lum_pct.abs() >= p.grey_lum_pct.abs() {
                            p.white_lum_pct
                        } else {
                            p.grey_lum_pct
                        },
                        p.white_duv.max(p.grey_duv),
                        match p.band {
                            uniformity::Band::Good => "good",
                            uniformity::Band::Fair => "fair",
                            uniformity::Band::Poor => "POOR",
                        }
                    )
                })
                .collect();
            println!("  {}", row.join("  "));
        }
        println!(
            "worst brightness {:.1}%  worst colour {:.4}  good {} of {}  score {:.2}  {}",
            s.worst_lum_pct,
            s.worst_duv,
            s.good,
            s.points.len(),
            s.score,
            if s.pass { "PASS" } else { "needs attention" }
        );
    }
    Ok(())
}

/// `reminders`: which screens on the stick are due a check, today.
pub fn reminders() -> Result<()> {
    let today = chrono::Local::now().date_naive();
    let due = history::all_due(today);
    if due.is_empty() {
        println!("nothing is due");
    }
    for r in due {
        println!(
            "{}: {} {}",
            r.name,
            r.kind,
            r.days
                .map_or("never done".to_string(), |d| format!("{d} days ago"))
        );
    }
    Ok(())
}

/// `meter-check`: a reading of a screen against the saved reference of its own model.
pub fn meter_check(library: &str, xy: &str, nits: f64) -> Result<()> {
    let all = references::load_all();
    let r = references::for_library(&all, library)
        .with_context(|| format!("no saved reference for {library}"))?;
    let sc = validate::self_check(&validate::limits()?, r, pair(xy)?, nits);
    println!(
        "{}: white {:.4},{:.4} {:.1} cd/m2 saved; off by {:.4} du'v' (limit {:.4}) and {:.1}% (limit {:.0}%): {}",
        r.name,
        r.white_xy[0],
        r.white_xy[1],
        r.nits,
        sc.duv,
        sc.max_duv,
        sc.nits_pct,
        sc.max_nits_pct,
        if sc.pass {
            "the colorimeter and the screen agree"
        } else {
            "the colorimeter or the screen has changed"
        }
    );
    Ok(())
}

/// `fine-tune`: what a nudge does: the new white, how it would be applied, and the matched patch codes.
#[allow(clippy::too_many_arguments)]
pub fn fine_tune(
    base: &str,
    du: f64,
    dv: f64,
    gains: bool,
    nits_a: f64,
    nits_b: f64,
    gamma: f64,
    primaries: Option<&str>,
) -> Result<()> {
    let rules = finetune::rules()?;
    let base_xy = pair(base)?;
    let n = Nudge { du, dv };
    let target = finetune::target_xy(base_xy, n);
    println!(
        "nudge {:.4} in u'v' ({:+.4}, {:+.4}): white {:.4},{:.4} -> {:.4},{:.4}; route {:?}",
        n.len(),
        du,
        dv,
        base_xy[0],
        base_xy[1],
        target[0],
        target[1],
        finetune::route(&rules, n, gains)
    );
    let (wa, wb) = finetune::matched_codes(
        rules.patch.white_level / 100.0,
        (nits_a, gamma),
        (nits_b, gamma),
    );
    let (ga, gb) = finetune::matched_codes(
        rules.patch.grey_level / 100.0,
        (nits_a, gamma),
        (nits_b, gamma),
    );
    println!(
        "patches at the same luminance: white {:.3} and {:.3}, grey {:.3} and {:.3} (codes 0 to 1 of the screens at {nits_a} and {nits_b} cd/m2)",
        wa, wb, ga, gb
    );
    if let Some(p) = primaries {
        let v: Vec<f64> = p
            .split(',')
            .map(|x| x.trim().parse())
            .collect::<Result<_, _>>()
            .context("primaries are six numbers: rx,ry,gx,gy,bx,by")?;
        if v.len() != 6 {
            bail!("primaries are six numbers: rx,ry,gx,gy,bx,by");
        }
        let prim = [[v[0], v[1]], [v[2], v[3]], [v[4], v[5]]];
        let rgb = finetune::preview_rgb(wa, gamma, Some(prim), base_xy, target);
        println!("this screen's white patch to draw: {rgb:?}");
    }
    let (rb, vb) = (rules.pad.half, rules.pad.extended_half);
    println!(
        "box +-{rb} (wider +-{vb}), step {}, ignore under {}",
        rules.pad.step, rules.pad.ignore_below
    );
    Ok(())
}
