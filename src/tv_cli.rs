//! The commands of TV mode. None of them touches a screen or sends anything to a network device: `tv-plan` runs a whole
//! session against a model TV in memory, `tv-guard` shows what the guard allows and refuses, `tv-patterns` writes files to a
//! folder, the others compute from numbers or read the library.

use crate::{
    argyll::Curve,
    data,
    tv::{
        config::{config, patterns},
        guide::guide,
        link::{Body, Guard},
        patterns as pat,
        session::{self, Flags},
        wb,
    },
};
use anyhow::{Context, Result, bail};
use serde_json::json;
use std::{path::Path, time::Instant};

/// `tv-guide`: the televisions in the library, or the guidance for one.
pub fn tv_guide(model: Option<&str>, json: bool) -> Result<()> {
    let (cfg, p) = (config()?, patterns()?);
    let lib = data::library();
    let tvs = lib.tv_models();
    let Some(q) = model else {
        let mut brands = std::collections::BTreeMap::<String, usize>::new();
        for m in &tvs {
            *brands.entry(m.brand.clone()).or_default() += 1;
        }
        println!("{} televisions in the library", tvs.len());
        for (b, n) in brands {
            let control = cfg.brand_of(&b).map(|(k, _)| k).unwrap_or("guided only");
            println!("  {b}: {n} models (control: {control})");
        }
        return Ok(());
    };
    let q = q.to_lowercase();
    let m = tvs
        .iter()
        .find(|m| {
            m.slug == q
                || m.model.to_lowercase().contains(&q)
                || m.aliases.iter().any(|a| a.to_lowercase().contains(&q))
        })
        .with_context(|| format!("no television matches {q}"))?;
    let g = guide(m, &cfg, &p);
    if json {
        println!("{}", serde_json::to_string_pretty(&g)?);
        return Ok(());
    }
    println!("{} {}", g.brand, g.model);
    println!(
        "  control built: {}",
        g.control.as_deref().unwrap_or("no (guided steps)")
    );
    if let Some(b) = &g.best {
        println!("  measure in: {b}");
    }
    if !g.avoid.is_empty() {
        println!("  avoid: {}", g.avoid.join("; "));
    }
    for l in &g.lines {
        println!("  {}: {}", l.label, l.text);
    }
    println!(
        "  white-balance menus: {}",
        if g.menus.is_empty() {
            "not said".into()
        } else {
            g.menus.join(", ")
        }
    );
    println!("  not yet checked: {}", g.not_checked.len());
    println!("  sources: {}", g.sources.len());
    Ok(())
}

/// `tv-patterns`: write the pattern pack to a folder.
pub fn tv_patterns(out: &Path, size: Option<&str>, video: bool) -> Result<()> {
    let p = patterns()?;
    let size = size.unwrap_or(&p.default_resolution).to_string();
    let t = Instant::now();
    let app_src = crate::paths::data_dir()
        .join("tv")
        .join("apps")
        .join("patch-web");
    let rep = pat::write_pack(&p, out, &size, video, Some(&app_src))?;
    println!(
        "{} stills at {size} in {} ({:.1} s)",
        rep.stills,
        rep.folder.display(),
        t.elapsed().as_secs_f64()
    );
    println!("step list: {}", rep.list_file.display());
    if let Some(v) = &rep.video {
        println!("video: {}", v.display());
    }
    if let Some(n) = &rep.video_note {
        println!("video note: {n}");
    }
    if let Some(a) = &rep.app_folder {
        println!("patch web app: {}", a.display());
    }
    let (w, h) = pat::window_size(
        p.resolution
            .iter()
            .find(|r| r.name == size)
            .map_or(1920, |r| r.width),
        p.resolution
            .iter()
            .find(|r| r.name == size)
            .map_or(1080, |r| r.height),
        p.window.percent,
    );
    println!(
        "window: {w} x {h} px = {:.1}% of the screen area",
        p.window.percent
    );
    Ok(())
}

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

/// `tv-wb`: the live meter's arrows for one reading of a grey step.
#[allow(clippy::too_many_arguments)]
pub fn tv_wb(
    xy: &str,
    nits: f64,
    ire: f64,
    white: f64,
    black: f64,
    gamma: f64,
    menu: &str,
) -> Result<()> {
    let p = patterns()?;
    let a = wb::advise(
        &p.meter,
        wb::xyz_of(xy_pair(xy)?, nits),
        ire,
        &Curve::Bt1886(gamma),
        white,
        black,
    );
    println!("grey step {ire:.0}% read {nits} cd/m2 at {xy}");
    for r in &a.arrows {
        println!(
            "  {:?}: {:+.1}% -> {:?} ({:?})",
            r.channel, r.pct, r.dir, r.size
        );
    }
    println!(
        "  brightness: {:?} ({:+.1}% against the {gamma} curve); {:.4} from D65",
        a.light, a.light_pct, a.duv
    );
    if let Some(m) = p.menu.get(menu) {
        println!(
            "  in the {} menu this is {:?}",
            m.name,
            wb::control_for(menu, &m.points, ire)
        );
    }
    Ok(())
}

/// `tv-range`: the range verdict for readings "code:cd/m2,...".
pub fn tv_range(readings: &str) -> Result<()> {
    let p = patterns()?;
    let r: Vec<(u32, f64)> = readings
        .split(',')
        .filter_map(|x| {
            let (c, v) = x.split_once(':')?;
            Some((c.trim().parse().ok()?, v.trim().parse().ok()?))
        })
        .collect();
    println!(
        "{:?} from {} readings (codes asked for: {:?})",
        wb::range_verdict(&p.range, &r),
        r.len(),
        p.range.codes
    );
    Ok(())
}

/// `tv-plan`: a whole session against the model TV.
pub fn tv_plan(
    brand: &str,
    work: &Path,
    set: &[String],
    ignore: &[String],
    put_back: bool,
    tools: bool,
) -> Result<()> {
    let cfg = config()?;
    let changes: Vec<(String, String)> = set
        .iter()
        .map(|s| {
            let (k, v) = s
                .split_once('=')
                .context("write each change as setting=value")?;
            Ok((k.to_string(), v.to_string()))
        })
        .collect::<Result<_>>()?;
    let t = Instant::now();
    let rep = session::dry_session(&cfg, brand, work, &changes, ignore, put_back, tools)?;
    for l in &rep.lines {
        println!("{l}");
    }
    println!(
        "\nRequests the model TV received ({}), secrets hidden:",
        rep.sent.len()
    );
    for s in &rep.sent {
        println!("  {}", s.chars().take(200).collect::<String>());
    }
    println!(
        "\nwhole session {:.2} s; nothing was sent to a real device",
        t.elapsed().as_secs_f64()
    );
    Ok(())
}

/// `tv-guard`: what the guard allows and refuses, request by request.
pub fn tv_guard() -> Result<()> {
    let cfg = config()?;
    let s = |t: &str| t.to_string();
    let cases: Vec<(&str, Body)> = vec![
        (
            "lg",
            Body::Ssap {
                uri: s("settings/getSystemSettings"),
                payload: json!({"category":"picture","keys":["backlight"]}),
            },
        ),
        (
            "lg",
            Body::Luna {
                target: s("com.webos.settingsservice/setSystemSettings"),
                params: json!({"category":"picture$hdmi1.expert1.2d.x","settings":{"backlight":40}}),
            },
        ),
        (
            "lg",
            Body::Ssap {
                uri: s("system.notifications/createAlert"),
                payload: json!({}),
            },
        ),
        (
            "lg",
            Body::Luna {
                target: s("com.webos.service.pqcontroller/setWhiteBalance"),
                params: json!({"colorTemp":"warm"}),
            },
        ),
        (
            "lg",
            Body::Luna {
                target: s("com.webos.service.oledepl/setTemporalPeakControl"),
                params: json!({"enable":true}),
            },
        ),
        (
            "lg",
            Body::Luna {
                target: s("com.webos.service.config/setConfigs"),
                params: json!({}),
            },
        ),
        (
            "lg",
            Body::Luna {
                target: s("com.webos.service.tvpower/power/reboot"),
                params: json!({}),
            },
        ),
        (
            "lg",
            Body::Ssap {
                uri: s("externalpq/setExternalPqData"),
                payload: json!({"command":"CAL_START","picMode":"expert1"}),
            },
        ),
        (
            "lg",
            Body::Ssap {
                uri: s("externalpq/setExternalPqData"),
                payload: json!({"command":"1D_DPG_DATA","dataOpt":1}),
            },
        ),
        (
            "lg",
            Body::Ssap {
                uri: s("externalpq/setExternalPqData"),
                payload: json!({"command":"PTN_CTRL","enable":"true","numOfBox":2,"ptnType":0,"programID":1}),
            },
        ),
        (
            "samsung",
            Body::Rpc {
                method: s("contrastControl"),
                params: json!({"contrast": 30}),
            },
        ),
        (
            "samsung",
            Body::Key {
                name: s("KEY_FACTORY"),
            },
        ),
        (
            "samsung",
            Body::Rpc {
                method: s("remoteKeyControl"),
                params: json!({"remoteKey":"KEY_FACTORY"}),
            },
        ),
        (
            "samsung",
            Body::Rpc {
                method: s("powerControl"),
                params: json!({"power":"reboot"}),
            },
        ),
        (
            "sony",
            Body::Rest {
                service: s("video"),
                method: s("setPictureQualitySettings"),
                version: s("1.0"),
                params: json!([{"settings":[{"target":"pictureMode","value":"cinema"}]}]),
            },
        ),
        (
            "sony",
            Body::Adb {
                args: [
                    "shell",
                    "pm",
                    "grant",
                    "com.example.app",
                    "android.permission.WRITE_SECURE_SETTINGS",
                ]
                .map(s)
                .to_vec(),
            },
        ),
        (
            "sony",
            Body::Adb {
                args: ["shell", "settings", "put", "global", "adb_enabled", "0"]
                    .map(s)
                    .to_vec(),
            },
        ),
        (
            "sony",
            Body::Adb {
                args: ["shell", "pm", "uninstall", "com.sony.dtv.something"]
                    .map(s)
                    .to_vec(),
            },
        ),
        (
            "sony",
            Body::Adb {
                args: ["uninstall", "com.monitorcalibrator.patches"]
                    .map(s)
                    .to_vec(),
            },
        ),
        (
            "sony",
            Body::Adb {
                args: ["uninstall", "com.sony.dtv.something"].map(s).to_vec(),
            },
        ),
        (
            "sony",
            Body::Rest {
                service: s("appControl"),
                method: s("installApp"),
                version: s("1.0"),
                params: json!([]),
            },
        ),
        ("sony", Body::Key { name: s("UP") }),
        ("sony", Body::Key { name: s("HOME") }),
    ];
    for (brand, body) in cases {
        let g = Guard::new(brand, &cfg)?;
        let verdict = match g.check(&body) {
            Ok(()) => "allowed".to_string(),
            Err(e) => format!("REFUSED: {e}"),
        };
        println!(
            "{brand:8} {:75} {verdict}",
            body.describe().chars().take(75).collect::<String>()
        );
    }
    Ok(())
}

/// `tv-cleanup`: what each brand closes at the end of a session.
pub fn tv_cleanup(brand: Option<&str>) -> Result<()> {
    let cfg = config()?;
    let texts = data::Texts::load()?;
    for (id, b) in &cfg.brand {
        if brand.is_some_and(|x| x != id) {
            continue;
        }
        println!("{}", b.name);
        for c in session::cleanup_lines(b, &Flags::all()) {
            println!(
                "  [{}] {}: {}",
                if c.machine { "program" } else { "you" },
                c.id,
                texts.get(&c.text)
            );
            if let Some(k) = c.check {
                println!("      check: {}", texts.get(&k));
            }
        }
    }
    Ok(())
}

/// `small-check`: how a screen of this size is treated.
pub fn small_check(inches: Option<f64>, model: Option<&str>) -> Result<()> {
    let lib = data::library();
    if let Some(slug) = model {
        let m = lib
            .model(slug)
            .with_context(|| format!("no model {slug} in the library"))?;
        println!(
            "{} {}: {}",
            m.brand,
            m.model.chars().take(60).collect::<String>(),
            if lib.is_curve_only(slug) {
                "the correction is a curve this computer applies; it is lost on any other source (warning shown)"
            } else {
                "settings the kit can change, no curve-only warning"
            }
        );
    }
    if let Some(inches) = inches {
        match lib.small_fallback(Some(inches)) {
            Some(m) => println!(
                "{inches} inch with no better match: generic small screen ({} {}); the curve applies only from this computer",
                m.brand, m.model
            ),
            None => println!("{inches} inch: not treated as a small display"),
        }
    }
    Ok(())
}
