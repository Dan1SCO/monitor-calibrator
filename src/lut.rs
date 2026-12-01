//! 3D LUT export: Argyll's `collink` links a source colour space (sRGB or Rec.709 with a chosen curve) to the screen's
//! measured profile and writes the table as a `.cube` or madVR `.3dlut` file. Every choice and flag is in
//! `data/lut.toml`; this file joins them, names the files, and checks the result.
//!
//! The check (`verify`) sends a grey ramp and the corner colours through the link and the screen's profile with
//! `fakeread -p`, and compares them with what the chosen curve and primaries should give. It proves the table's maths
//! against the profile. It does not measure the screen.

use crate::{argyll, data::read_toml, paths, ti3::Ti3};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct Input {
    pub id: String,
    pub label_key: String,
    pub profile: String,
    pub short: String,
    pub primaries: [[f64; 2]; 3],
}

#[derive(Debug, Clone, Deserialize)]
pub struct CurveOpt {
    pub id: String,
    pub label_key: String,
    pub flag: String,
    pub kind: String,
    pub gamma: f64,
    pub short: String,
    #[serde(default)]
    pub only_input: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RangeOpt {
    pub id: String,
    pub label_key: String,
    pub encode_in: String,
    pub encode_out: String,
    pub short: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Format {
    pub id: String,
    pub label_key: String,
    pub flag: String,
    pub ext: String,
    pub uses_size: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CalOpt {
    pub id: String,
    pub label_key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Preset {
    pub id: String,
    pub label_key: String,
    pub note_key: String,
    pub input: String,
    pub curve: String,
    pub range: String,
    pub format: String,
    pub sizes: Vec<u32>,
    pub calibration: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VerifyCfg {
    pub grey_steps: usize,
    pub grey_from_pct: f64,
    pub grey_l_worst: f64,
    pub grey_l_mean: f64,
    pub grey_uv_worst: f64,
    pub colour_uv_worst: f64,
    pub clip_margin: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub sizes: Vec<u32>,
    pub default_size: u32,
    pub quality: String,
    pub intent: String,
    pub input: Vec<Input>,
    pub curve: Vec<CurveOpt>,
    pub range: Vec<RangeOpt>,
    pub format: Vec<Format>,
    pub calibration: Vec<CalOpt>,
    pub preset: Vec<Preset>,
    pub verify: VerifyCfg,
}

pub fn config() -> Result<Config> {
    let c: Config = read_toml(&paths::data_dir().join("lut.toml"))?;
    if !c.sizes.contains(&c.default_size) {
        bail!("lut.toml: default_size is not one of the sizes");
    }
    Ok(c)
}

/// What the person chose, as ids from `lut.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub input: String,
    pub curve: String,
    pub range: String,
    pub format: String,
    pub size: u32,
    pub calibration: String,
}

struct Resolved<'a> {
    input: &'a Input,
    curve: &'a CurveOpt,
    range: &'a RangeOpt,
    format: &'a Format,
}

impl Config {
    pub fn preset_spec(&self, id: &str, size: Option<u32>) -> Result<Spec> {
        let p = self
            .preset
            .iter()
            .find(|p| p.id == id)
            .with_context(|| format!("no LUT preset called {id}"))?;
        let size = size.unwrap_or(p.sizes[0]);
        if !p.sizes.contains(&size) {
            bail!("the {id} preset offers sizes {:?}", p.sizes);
        }
        Ok(Spec {
            input: p.input.clone(),
            curve: p.curve.clone(),
            range: p.range.clone(),
            format: p.format.clone(),
            size,
            calibration: p.calibration.clone(),
        })
    }

    fn resolve(&self, s: &Spec) -> Result<Resolved<'_>> {
        let input = self
            .input
            .iter()
            .find(|x| x.id == s.input)
            .with_context(|| format!("unknown input {}", s.input))?;
        let curve = self
            .curve
            .iter()
            .find(|x| x.id == s.curve)
            .with_context(|| format!("unknown curve {}", s.curve))?;
        if curve.only_input.as_ref().is_some_and(|i| *i != input.id) {
            bail!("the {} curve goes only with its own input", curve.id);
        }
        let range = self
            .range
            .iter()
            .find(|x| x.id == s.range)
            .with_context(|| format!("unknown range {}", s.range))?;
        let format = self
            .format
            .iter()
            .find(|x| x.id == s.format)
            .with_context(|| format!("unknown format {}", s.format))?;
        if !self.sizes.contains(&s.size) {
            bail!("size {} is not one of {:?}", s.size, self.sizes);
        }
        if !self.calibration.iter().any(|c| c.id == s.calibration) {
            bail!("unknown calibration choice {}", s.calibration);
        }
        Ok(Resolved {
            input,
            curve,
            range,
            format,
        })
    }

    /// The words of the file name after the screen's name: `LUT Rec709 BT.1886 video 33` (the date follows).
    pub fn target_word(&self, s: &Spec) -> Result<String> {
        let r = self.resolve(s)?;
        let size = if r.format.uses_size {
            format!(" {}", s.size)
        } else {
            String::new()
        };
        Ok(format!(
            "LUT {} {} {}{size}",
            r.input.short, r.curve.short, r.range.short
        ))
    }

    pub fn extension(&self, s: &Spec) -> Result<String> {
        Ok(self.resolve(s)?.format.ext.clone())
    }
}

/// Argyll's `ref` folder, next to its `bin`.
pub fn ref_dir() -> Result<PathBuf> {
    paths::argyll_bin()
        .and_then(|b| b.parent().map(|p| p.join("ref")))
        .filter(|p| p.is_dir())
        .context("the colour tools' ref folder is missing from the stick")
}

/// The `collink` arguments for a spec. `cal` is the screen's `.cal` file, needed when the table carries the curves.
pub fn collink_args(
    cfg: &Config,
    s: &Spec,
    source: &Path,
    display: &Path,
    link: &Path,
    cal: Option<&Path>,
    description: &str,
) -> Result<Vec<String>> {
    let r = cfg.resolve(s)?;
    let mut a = vec![
        format!("-q{}", cfg.quality),
        format!("-i{}", cfg.intent),
        format!("-o{}", cfg.intent),
        format!("-3{}", r.format.flag),
        format!("-e{}", r.range.encode_in),
        format!("-E{}", r.range.encode_out),
    ];
    if r.format.uses_size {
        a.push(format!("-r{}", s.size));
    }
    if !r.curve.flag.is_empty() {
        a.extend(["-I".to_string(), r.curve.flag.clone()]);
    }
    if s.calibration == "baked" {
        let cal = cal.context("this choice needs the screen's calibration (.cal) file")?;
        // collink -a applies the curves after the link; for madVR -H appends them to the table instead.
        a.push(if r.format.id == "madvr" { "-H" } else { "-a" }.to_string());
        a.push(cal.display().to_string());
    }
    a.extend([
        "-D".to_string(),
        description.to_string(),
        source.display().to_string(),
        display.display().to_string(),
        link.display().to_string(),
    ]);
    Ok(a)
}

// ---- the check ----------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Check {
    pub pass: bool,
    /// Worst and average lightness error of the greys, in L*.
    pub grey_l_worst: f64,
    pub grey_l_mean: f64,
    /// Worst colour shift of a grey from the screen's own white, in u'v'.
    pub grey_uv_worst: f64,
    /// Worst colour shift of the corner colours the screen can show, and how many were judged of how many.
    pub colour_uv_worst: Option<f64>,
    pub colours_judged: usize,
    pub colours_total: usize,
    /// Plain lines about the file itself (size, range of values, a rising grey line).
    pub file: Vec<String>,
    /// Anything that could not be checked, in plain words.
    pub notes: Vec<String>,
}

impl Check {
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![format!(
            "greys: worst {:.2} L*, average {:.2} L*, worst colour shift {:.4} (u'v')",
            self.grey_l_worst, self.grey_l_mean, self.grey_uv_worst
        )];
        match self.colour_uv_worst {
            Some(c) => v.push(format!(
                "colours: {} of {} inside the screen's range, worst shift {c:.4} (u'v')",
                self.colours_judged, self.colours_total
            )),
            None => v.push("colours: none inside the screen's range to judge".into()),
        }
        v.extend(self.file.iter().cloned());
        v.extend(self.notes.iter().cloned());
        v.push(if self.pass { "PASS" } else { "FAIL" }.into());
        v
    }
}

fn lstar(y: f64) -> f64 {
    if y > 0.008856 {
        116.0 * y.cbrt() - 16.0
    } else {
        903.3 * y
    }
}

fn srgb_eotf(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// The luminance, as a share of the screen's white, that the chosen curve gives at signal `p` (0 to 1) on a screen
/// whose black is `b` of its white.
fn expected_y(c: &CurveOpt, p: f64, b: f64) -> f64 {
    let g = c.gamma;
    match c.kind.as_str() {
        "bt1886" => {
            if b <= 0.0 {
                return p.powf(g);
            }
            let (lw, lb) = (1.0f64, b.powf(1.0 / g));
            let (a, k) = ((lw - lb).powf(g), lb / (lw - lb));
            a * (p + k).max(0.0).powf(g)
        }
        "power_effective" => {
            // The effective value is the power that puts 50 % at the same output as a perfect black would.
            let p_eff = (((0.5f64).powf(g) - b) / (1.0 - b)).ln() / 0.5f64.ln();
            b + (1.0 - b) * p.powf(p_eff)
        }
        // The profile's own curve is used as it is: the screen's black only lifts the darkest steps (Argyll's result,
        // read from a check against a profile with a raised black).
        "srgb" => srgb_eotf(p).max(b),
        _ => b + (1.0 - b) * p.powf(g),
    }
}

fn uv(xyz: [f64; 3]) -> [f64; 2] {
    let d = xyz[0] + 15.0 * xyz[1] + 3.0 * xyz[2];
    if d <= 0.0 {
        return [0.0, 0.0];
    }
    [4.0 * xyz[0] / d, 9.0 * xyz[1] / d]
}

fn xy_of(xyz: [f64; 3]) -> [f64; 2] {
    let s = xyz[0] + xyz[1] + xyz[2];
    if s <= 0.0 {
        return [0.0, 0.0];
    }
    [xyz[0] / s, xyz[1] / s]
}

fn uv_from_xy(xy: [f64; 2]) -> [f64; 2] {
    uv([xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]])
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn inside(tri: &[[f64; 2]; 3], p: [f64; 2]) -> bool {
    let s = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (a[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (a[1] - c[1])
    };
    let (d1, d2, d3) = (
        s(p, tri[0], tri[1]),
        s(p, tri[1], tri[2]),
        s(p, tri[2], tri[0]),
    );
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// XYZ of a colour made of primaries `prim` (xy) with the white `white` (xy, Y = 1), for linear weights `lin`.
fn mix(prim: &[[f64; 2]; 3], white: [f64; 2], lin: [f64; 3]) -> [f64; 3] {
    let col = |xy: [f64; 2]| [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]];
    let p = [col(prim[0]), col(prim[1]), col(prim[2])];
    let w = [
        white[0] / white[1],
        1.0,
        (1.0 - white[0] - white[1]) / white[1],
    ];
    // Solve P s = w for the channel weights (Cramer's rule on the 3x3 of column vectors).
    let det = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        a[0] * (b[1] * c[2] - b[2] * c[1]) - b[0] * (a[1] * c[2] - a[2] * c[1])
            + c[0] * (a[1] * b[2] - a[2] * b[1])
    };
    let d = det(p[0], p[1], p[2]);
    let s = [
        det(w, p[1], p[2]) / d,
        det(p[0], w, p[2]) / d,
        det(p[0], p[1], w) / d,
    ];
    let mut out = [0.0; 3];
    for k in 0..3 {
        for c in 0..3 {
            out[k] += p[c][k] * s[c] * lin[c];
        }
    }
    out
}

fn write_ti1(path: &Path, rows: &[[f64; 3]]) -> Result<()> {
    let mut t = String::from(
        "CTI1\n\nDESCRIPTOR \"LUT check\"\nKEYWORD \"COLOR_REP\"\nCOLOR_REP \"RGB\"\n\nNUMBER_OF_FIELDS 4\nBEGIN_DATA_FORMAT\nSAMPLE_ID RGB_R RGB_G RGB_B\nEND_DATA_FORMAT\n\n",
    );
    t.push_str(&format!("NUMBER_OF_SETS {}\nBEGIN_DATA\n", rows.len()));
    for (i, r) in rows.iter().enumerate() {
        t.push_str(&format!("{} {:.4} {:.4} {:.4}\n", i + 1, r[0], r[1], r[2]));
    }
    t.push_str("END_DATA\n");
    std::fs::write(path, t).with_context(|| format!("cannot write {}", path.display()))
}

/// The six corner colours the check sends through (100 % of one or two channels), as device percentages and linear
/// weights.
const CORNERS: [[f64; 3]; 6] = [
    [100.0, 0.0, 0.0],
    [0.0, 100.0, 0.0],
    [0.0, 0.0, 100.0],
    [0.0, 100.0, 100.0],
    [100.0, 0.0, 100.0],
    [100.0, 100.0, 0.0],
];

/// Check a finished link: the table's own file, and the greys and corner colours through `fakeread`.
pub fn verify(
    cfg: &Config,
    s: &Spec,
    link: &Path,
    display: &Path,
    cal: Option<&Path>,
    work: &Path,
    table: &Path,
) -> Result<Check> {
    let r = cfg.resolve(s)?;
    let v = &cfg.verify;
    let mut check = Check::default();
    // The table file.
    match r.format.id.as_str() {
        "cube" => check_cube(table, s.size, &mut check)?,
        _ => check_madvr(table, &mut check)?,
    }
    // Grey ramp and corners through the link, and the corners through the screen's profile alone.
    let mut rows: Vec<[f64; 3]> = (0..v.grey_steps)
        .map(|i| {
            let p = 100.0 * i as f64 / (v.grey_steps - 1) as f64;
            [p, p, p]
        })
        .collect();
    rows.extend(CORNERS);
    let base = work.join("lutcheck");
    write_ti1(&base.with_extension("ti1"), &rows)?;
    let mut args = vec![
        format!("-e{}", r.range.encode_in),
        format!("-E{}", r.range.encode_out),
    ];
    if s.calibration == "baked" {
        // The curves the table carries are taken out again, so the screen's profile sees what the screen would show.
        args.extend([
            "-K".to_string(),
            cal.context("the calibration file is needed to check this table")?
                .display()
                .to_string(),
        ]);
    }
    args.extend([
        "-p".to_string(),
        link.display().to_string(),
        display.display().to_string(),
        base.display().to_string(),
    ]);
    let run = argyll::run("fakeread", &args, 0, |_| {})?;
    if !run.ok() {
        bail!("fakeread failed: {}", run.lines.join(" / "));
    }
    let sim = Ti3::read(&base.with_extension("ti3"))?;
    // The screen's own corners, for the colours it can show.
    let base2 = work.join("lutcheck-screen");
    write_ti1(
        &base2.with_extension("ti1"),
        &[
            [100.0, 100.0, 100.0],
            [100.0, 0.0, 0.0],
            [0.0, 100.0, 0.0],
            [0.0, 0.0, 100.0],
        ],
    )?;
    let run2 = argyll::run(
        "fakeread",
        &[display.display().to_string(), base2.display().to_string()],
        0,
        |_| {},
    )?;
    if !run2.ok() {
        bail!("fakeread failed: {}", run2.lines.join(" / "));
    }
    let own = Ti3::read(&base2.with_extension("ti3"))?;

    let grey = |i: usize| sim.patches[i];
    let white = grey(v.grey_steps - 1).xyz;
    let black = grey(0).xyz;
    if white[1] <= 0.0 {
        bail!("the screen's profile gave no white: it cannot be used for a table");
    }
    let (yw, b) = (white[1], black[1] / white[1]);
    let w_xy = xy_of(white);
    let w_uv = uv(white);
    let (mut worst, mut sum, mut n, mut uv_worst) = (0.0f64, 0.0f64, 0usize, 0.0f64);
    for i in 0..v.grey_steps {
        let p = i as f64 / (v.grey_steps - 1) as f64;
        if p * 100.0 < v.grey_from_pct {
            continue;
        }
        let got = lstar(grey(i).xyz[1] / yw);
        let want = lstar(expected_y(r.curve, p, b));
        let e = (got - want).abs();
        worst = worst.max(e);
        sum += e;
        n += 1;
        uv_worst = uv_worst.max(dist(uv(grey(i).xyz), w_uv));
    }
    check.grey_l_worst = worst;
    check.grey_l_mean = if n > 0 { sum / n as f64 } else { 0.0 };
    check.grey_uv_worst = uv_worst;

    // Corner colours: judged when the colour the source asks for is inside the triangle the screen itself can show.
    let tri = [
        xy_of(own.patches[1].xyz),
        xy_of(own.patches[2].xyz),
        xy_of(own.patches[3].xyz),
    ];
    check.colours_total = CORNERS.len();
    let mut cw: Option<f64> = None;
    for (k, c) in CORNERS.iter().enumerate() {
        let lin = [c[0] / 100.0, c[1] / 100.0, c[2] / 100.0];
        let want_xy = xy_of(mix(&r.input.primaries, w_xy, lin));
        if !inside(&tri, want_xy) {
            continue;
        }
        check.colours_judged += 1;
        let got = sim.patches[v.grey_steps + k].xyz;
        let e = dist(uv(got), uv_from_xy(want_xy));
        cw = Some(cw.map_or(e, |x: f64| x.max(e)));
    }
    check.colour_uv_worst = cw;
    if s.calibration == "baked" {
        check
            .notes
            .push("the table's own curves were taken out again for this check".into());
    }
    check.pass = check.grey_l_worst <= v.grey_l_worst
        && check.grey_l_mean <= v.grey_l_mean
        && check.grey_uv_worst <= v.grey_uv_worst
        && cw.is_none_or(|c| c <= v.colour_uv_worst)
        && check.file.iter().all(|l| !l.starts_with("PROBLEM"));
    Ok(check)
}

fn check_cube(path: &Path, size: u32, c: &mut Check) -> Result<()> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut n = 0usize;
    let mut rows: Vec<[f64; 3]> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if let Some(v) = l.strip_prefix("LUT_3D_SIZE") {
            n = v.trim().parse().unwrap_or(0);
        } else if !l.is_empty()
            && !l.starts_with('#')
            && !l.chars().next().is_some_and(|c| c.is_alphabetic())
        {
            let v: Vec<f64> = l
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            if v.len() == 3 {
                rows.push([v[0], v[1], v[2]]);
            }
        }
    }
    if n != size as usize {
        c.file.push(format!(
            "PROBLEM: the file says {n} points, {size} were asked for"
        ));
        return Ok(());
    }
    if rows.len() != n * n * n {
        c.file.push(format!(
            "PROBLEM: {} rows in the file, {} expected",
            rows.len(),
            n * n * n
        ));
        return Ok(());
    }
    let (lo, hi) = rows
        .iter()
        .flatten()
        .fold((f64::MAX, f64::MIN), |(l, h), &x| (l.min(x), h.max(x)));
    if lo < -0.001 || hi > 1.001 {
        c.file.push(format!(
            "PROBLEM: values from {lo:.4} to {hi:.4} are outside 0 to 1"
        ));
    }
    // The grey diagonal (red varies fastest) must not fall.
    let mut prev = -1.0;
    let mut rising = true;
    for i in 0..n {
        let g = rows[i + i * n + i * n * n][1];
        if g + 1e-4 < prev {
            rising = false;
        }
        prev = g;
    }
    if !rising {
        c.file
            .push("PROBLEM: the grey line of the table goes down".into());
    }
    c.file.push(format!(
        "table file: {n} points a side, {} rows, values {lo:.3} to {hi:.3}, grey line rising",
        rows.len()
    ));
    Ok(())
}

fn check_madvr(path: &Path, c: &mut Check) -> Result<()> {
    let len = std::fs::metadata(path)?.len();
    let mut head = [0u8; 4];
    std::io::Read::read_exact(&mut std::fs::File::open(path)?, &mut head)?;
    if &head != b"3DLT" {
        c.file
            .push("PROBLEM: the file does not start with the madVR table marker".into());
    } else {
        c.file.push(format!(
            "madVR table: {:.0} MB, marker found",
            len as f64 / 1e6
        ));
    }
    if len < 50_000_000 {
        c.file.push(format!(
            "PROBLEM: only {len} bytes, a madVR table is about 100 MB"
        ));
    }
    Ok(())
}

// ---- export -------------------------------------------------------------------------------------------------------

#[derive(Debug)]
pub struct Exported {
    /// The finished table, named for people.
    pub table: PathBuf,
    pub check: Check,
}

/// Make the table for `spec` from `display` (the screen's measured profile). Scratch files go in `work`; the table is
/// copied to `out_dir` as `<stem>.<ext>` (a number is added when that name is taken).
#[allow(clippy::too_many_arguments)]
pub fn export(
    cfg: &Config,
    s: &Spec,
    display: &Path,
    cal: Option<&Path>,
    work: &Path,
    out_dir: &Path,
    stem: &str,
    mut on_line: impl FnMut(&str),
) -> Result<Exported> {
    let r = cfg.resolve(s)?;
    let source = ref_dir()?.join(&r.input.profile);
    if !source.is_file() {
        bail!("{} is missing from the colour tools", source.display());
    }
    if !display.is_file() {
        bail!("the screen's profile {} is missing", display.display());
    }
    std::fs::create_dir_all(work)?;
    std::fs::create_dir_all(out_dir)?;
    // Plain ASCII names for the colour tools; the people's names are applied when the table is copied out.
    let link = work.join("lut.icm");
    let table = work.join(format!("lut.{}", r.format.ext));
    for f in [&link, &table] {
        let _ = std::fs::remove_file(f);
    }
    let args = collink_args(cfg, s, &source, display, &link, cal, "LUT")?;
    let run = argyll::run("collink", &args, 0, &mut on_line)?;
    if !run.ok() || !table.is_file() {
        bail!(
            "collink failed: {}",
            run.lines
                .iter()
                .rev()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" / ")
        );
    }
    let check = verify(cfg, s, &link, display, cal, work, &table)?;
    let naming = crate::naming::Naming::load();
    let name = naming.unique_file(&[out_dir], stem, &r.format.ext);
    let dest = out_dir.join(name);
    std::fs::copy(&table, &dest).with_context(|| format!("cannot write {}", dest.display()))?;
    Ok(Exported { table: dest, check })
}
