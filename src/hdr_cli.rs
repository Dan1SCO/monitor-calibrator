//! The HDR commands. `hdr-info`, `hdr-plan` and `hdr-analyse` only read or compute; `hdr-profile` writes one new profile
//! file (it installs nothing and associates nothing); `hdr-window` opens the patch window for a moment over a small
//! rectangle to check that it works.

use crate::{display, hdr, hdr_window, mhc2, naming::Naming, profile};
use anyhow::{Context, Result, bail};
use chrono::Local;
use serde::Deserialize;
use std::path::Path;

/// `hdr-info`: for every screen, whether it can show HDR, whether HDR is on, and the HDR profile Windows holds for it.
pub fn info() -> Result<()> {
    for d in display::list()? {
        let state = match &d.hdr {
            Some(h) => format!("HDR supported {}, on {}", h.supported, h.enabled),
            None => "HDR state cannot be read".into(),
        };
        let prof = match profile::current_hdr(&d) {
            Ok(Some(p)) => {
                let kind = match std::fs::read(&p).map(|b| mhc2::read_info(&b)) {
                    Ok(Ok(i)) if i.is_identity() => "changes no colour",
                    Ok(Ok(_)) => "CHANGES the picture (matrix or curves)",
                    _ => "not an MHC2 profile",
                };
                format!("{} ({kind})", p.display())
            }
            Ok(None) => "none".into(),
            Err(e) => format!("cannot read ({e:#})"),
        };
        println!("{}: {state}; HDR profile: {prof}", d.name);
    }
    Ok(())
}

/// `hdr-plan`: the patches of the measurement for a made-up 2560x1440 screen (nothing is shown or measured).
pub fn plan() -> Result<()> {
    let cfg = hdr::config()?;
    let d = display::Display {
        width: 2560,
        height: 1440,
        ..Default::default()
    };
    let plan = hdr::build_plan(&cfg, &d);
    for p in &plan.patches {
        println!(
            "{:?}: window {:>5}%, PQ code {:.3} {:.3} {:.3} = {:.1} cd/m2",
            p.kind,
            p.window_pct,
            p.code[0],
            p.code[1],
            p.code[2],
            hdr::pq_to_nits(p.code[0].max(p.code[1]).max(p.code[2]))
        );
    }
    let secs = plan.patches.len() as u64 * (plan.settle_ms + plan.rest_ms + 3000) / 1000;
    println!(
        "{} patches, about {} minutes with the colorimeter",
        plan.patches.len(),
        secs.div_ceil(60)
    );
    Ok(())
}

#[derive(Deserialize)]
struct ReadingRow {
    kind: String,
    window_pct: f64,
    #[serde(default)]
    code: f64,
    #[serde(default)]
    channel: u8,
    nits: f64,
    xy: [f64; 2],
}

pub fn read_measured(file: &Path, cfg: &hdr::Config) -> Result<hdr::Measured> {
    let text = std::fs::read_to_string(file)?;
    let rows: Vec<ReadingRow> = serde_json::from_str(&text)?;
    let pc = hdr::nits_to_pq(cfg.measure.primary_nits);
    let mut m = hdr::Measured::default();
    for r in rows {
        let (kind, code) = match r.kind.as_str() {
            "black" => (hdr::Kind::Black, [0.0; 3]),
            "peak" => (hdr::Kind::Peak, [cfg.measure.peak_code; 3]),
            "track" => (hdr::Kind::Track, [r.code; 3]),
            "primary" => {
                let mut c = [0.0; 3];
                c[r.channel as usize] = pc;
                (hdr::Kind::Primary(r.channel), c)
            }
            other => bail!("unknown reading kind {other}"),
        };
        let xyz = [
            r.nits * r.xy[0] / r.xy[1],
            r.nits,
            r.nits * (1.0 - r.xy[0] - r.xy[1]) / r.xy[1],
        ];
        m.samples.push(hdr::Sample {
            kind,
            window_pct: r.window_pct,
            code,
            xyz,
        });
    }
    Ok(m)
}

fn print_analysis(a: &hdr::Analysis) {
    println!("peak by window size:");
    for (pct, n) in &a.peaks {
        println!("  {pct:>5}% {n:>8.1} cd/m2");
    }
    println!(
        "peak (counted window) {:.1}, full frame {:.1}, black {}",
        a.peak_nits,
        a.full_frame_nits,
        a.black_nits
            .map_or("below the colorimeter's limit".into(), |b| format!(
                "{b:.4}"
            ))
    );
    if let Some(w) = a.white_xy {
        println!("white x,y {:.4},{:.4}", w[0], w[1]);
    }
    if let Some(p) = a.primaries_xy {
        println!("primaries {p:?}");
    }
    println!("PQ tracking:");
    for t in &a.tracking {
        println!(
            "  code {:.2}: target {:>8.2}, measured {:>8.2} ({:+.1}%)",
            t.code, t.target_nits, t.nits, t.error_pct
        );
    }
    println!(
        "roll-off starts at code {}",
        a.rolloff_code.map_or("never".into(), |c| format!("{c:.2}"))
    );
    println!(
        "clip point {}",
        a.clip.map_or("none found".into(), |(c, n)| format!(
            "code {c:.2} = {n:.0} cd/m2"
        ))
    );
    for n in &a.notes {
        println!("note: {} {:?}", n.key, n.args);
    }
}

/// `hdr-analyse`: what a saved list of readings says, and the console helper's numbers. Reads files only.
pub fn analyse(file: &Path, meter_max: Option<f64>) -> Result<()> {
    let cfg = hdr::config()?;
    let m = read_measured(file, &cfg)?;
    let a = hdr::analyse(&cfg, &m, None, meter_max)?;
    print_analysis(&a);
    for c in hdr::console_help(&cfg, &a, cfg.profile.min_nits_when_unreadable) {
        println!("console {}:", c.label_key);
        for (k, v) in &c.rows {
            println!("  {k} = {v}");
        }
    }
    Ok(())
}

/// `hdr-profile`: write the Windows HDR profile for saved readings as a new file in `out`, read it back and ask
/// Windows to parse it. Installs nothing and associates nothing.
pub fn write_profile(file: &Path, name: &str, out: &Path) -> Result<()> {
    let cfg = hdr::config()?;
    let m = read_measured(file, &cfg)?;
    let a = hdr::analyse(&cfg, &m, None, None)?;
    let n = mhc2::Numbers::from_analysis(&a, &cfg.profile)
        .context("the readings lack the white or the primaries")?;
    let naming = Naming::load();
    let today = Local::now().date_naive();
    let title = naming.profile_title(name, &cfg.profile.target_word, today, false);
    let bytes = mhc2::build(&n, &title, &cfg.profile.copyright, chrono::Utc::now())?;
    std::fs::create_dir_all(out)?;
    let stem = naming.profile_stem(name, &cfg.profile.target_word, today, false);
    let path = out.join(naming.unique_file(&[out], &stem, "icm"));
    std::fs::write(&path, &bytes)?;
    println!("written {} ({} bytes)", path.display(), bytes.len());
    let info = mhc2::read_info(&std::fs::read(&path)?)?;
    println!(
        "read back: min {:.4}, peak {:.1}, full frame {:.1} cd/m2; {} curve entries; identity matrix {}; tags {}",
        info.min_nits,
        info.peak_nits,
        info.full_frame_nits,
        info.curve_entries,
        info.matrix_is_identity,
        info.tags.join(" ")
    );
    #[cfg(windows)]
    {
        let (valid, tag) = mhc2::windows_accepts(&path)?;
        println!("Windows reads it as a valid profile: {valid}; MHC2 tag present: {tag}");
    }
    Ok(())
}

/// `hdr-window`: open the patch window over a small rectangle (not the whole screen), show one dim patch, close it.
pub fn window(rect: (i32, i32, u32, u32), nits: f64, seconds: u64) -> Result<()> {
    let w = hdr_window::PatchWindow::open(rect)?;
    let c = hdr::nits_to_pq(nits);
    w.show(0.25, [c; 3])?;
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    w.show(0.0, [0.0; 3])?;
    w.close();
    println!("the HDR window opened with PQ {c:.3} ({nits} cd/m2) and closed");
    Ok(())
}
