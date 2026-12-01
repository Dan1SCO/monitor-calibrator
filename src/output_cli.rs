//! The commands of the HDR and 3D LUT extras. `lut` writes new table files only; `hdr-info`, `hdr-plan`, `hdr-analyse`,
//! `hdr-console` and `hdr-profile` read or compute from numbers (`hdr-profile` writes one new profile file).

use crate::{lut, naming::Naming};
use anyhow::{Result, bail};
use chrono::Local;
use std::path::PathBuf;

pub struct LutArgs {
    pub profile: PathBuf,
    pub name: String,
    pub preset: Option<String>,
    pub input: Option<String>,
    pub curve: Option<String>,
    pub range: Option<String>,
    pub format: Option<String>,
    pub size: Option<u32>,
    pub cal: Option<PathBuf>,
    pub baked: bool,
    pub out: PathBuf,
    pub work: PathBuf,
}

/// `lut`: make a 3D LUT from a screen's profile and check it. Writes new files only (the table in `--out`, scratch
/// files in `--work`).
pub fn lut(a: LutArgs) -> Result<()> {
    let cfg = lut::config()?;
    let mut spec = match &a.preset {
        Some(p) => cfg.preset_spec(p, a.size)?,
        None => lut::Spec {
            input: "rec709".into(),
            curve: "bt1886".into(),
            range: "full".into(),
            format: "cube".into(),
            size: a.size.unwrap_or(cfg.default_size),
            calibration: "loaded".into(),
        },
    };
    for (slot, v) in [
        (&mut spec.input, &a.input),
        (&mut spec.curve, &a.curve),
        (&mut spec.range, &a.range),
        (&mut spec.format, &a.format),
    ] {
        if let Some(v) = v {
            *slot = v.clone();
        }
    }
    if a.baked {
        spec.calibration = "baked".into();
    }
    let naming = Naming::load();
    let stem = naming.profile_stem(
        &a.name,
        &cfg.target_word(&spec)?,
        Local::now().date_naive(),
        false,
    );
    println!("making {stem}.{}", cfg.extension(&spec)?);
    let t = std::time::Instant::now();
    let done = lut::export(
        &cfg,
        &spec,
        &a.profile,
        a.cal.as_deref(),
        &a.work,
        &a.out,
        &stem,
        |_| {},
    )?;
    println!(
        "written {} ({:.1} s)",
        done.table.display(),
        t.elapsed().as_secs_f64()
    );
    for l in done.check.lines() {
        println!("  {l}");
    }
    if !done.check.pass {
        bail!("the table did not pass its check");
    }
    Ok(())
}

/// `lut-options`: the choices and presets (reads `data/lut.toml` only).
pub fn lut_options() -> Result<()> {
    let cfg = lut::config()?;
    let list = |what: &str, ids: Vec<String>| println!("{what}: {}", ids.join(", "));
    list("sizes", cfg.sizes.iter().map(u32::to_string).collect());
    list("inputs", cfg.input.iter().map(|x| x.id.clone()).collect());
    list("curves", cfg.curve.iter().map(|x| x.id.clone()).collect());
    list("ranges", cfg.range.iter().map(|x| x.id.clone()).collect());
    list("formats", cfg.format.iter().map(|x| x.id.clone()).collect());
    for p in &cfg.preset {
        let s = cfg.preset_spec(&p.id, None)?;
        println!(
            "preset {}: {} {} {} {} sizes {:?} -> {}",
            p.id,
            s.input,
            s.curve,
            s.range,
            s.format,
            p.sizes,
            cfg.target_word(&s)?
        );
    }
    Ok(())
}
