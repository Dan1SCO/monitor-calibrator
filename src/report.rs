//! The HTML report: one file, no scripts, one column, phone first, light and dark.
//! Neutral greys, one blue accent, green and red only beside an icon and words.

use crate::analyse::Analysis;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub what: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayResult {
    pub name: String,
    pub monitor_id: String,
    /// The target in plain words, for example "Dark room: white D65, gamma 2.4, 120 cd/m2".
    pub target: String,
    pub before: Option<Analysis>,
    pub after: Option<Analysis>,
    pub changes: Vec<Change>,
    /// What this display was matched to, and what could not be matched.
    pub matched_to: Option<String>,
    pub notes: Vec<String>,
    /// A line comparing with an earlier run, when there is one.
    pub drift: Option<String>,
    /// The goal white (xy) when it is not D65, because the screen was matched to another one.
    #[serde(default)]
    pub goal_xy: Option<[f64; 2]>,
    /// PASS or FAIL with each check, when the screen was checked.
    #[serde(default)]
    pub validation: Option<crate::validate::Validation>,
    /// The evenness check, when it was done in this visit.
    #[serde(default)]
    pub evenness: Option<crate::uniformity::Summary>,
    /// The colorimeter self-check, when it was done in this visit.
    #[serde(default)]
    pub meter: Option<crate::validate::SelfCheck>,
    /// The observer the readings were worked out with (its label) and the correction file used, in words.
    #[serde(default)]
    pub observer: Option<String>,
    #[serde(default)]
    pub correction: Option<String>,
    /// Draw the gamut chart. False for a reading made with another observer than the colorimeter's own: the chart's
    /// spectral locus is CIE 1931, so it would be compared with something it does not belong to.
    #[serde(default = "yes")]
    pub gamut_chart: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assessment {
    pub created: String,
    pub app_version: String,
    pub displays: Vec<DisplayResult>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Verdict on white: du'v' under 0.004 is good, under 0.008 fair.
fn white_verdict(duv: f64) -> (&'static str, &'static str, &'static str) {
    if duv < 0.004 {
        ("good", "\u{2713}", "White is neutral")
    } else if duv < 0.008 {
        ("fair", "\u{2022}", "White is slightly off")
    } else {
        ("bad", "\u{2715}", "White is visibly off")
    }
}

/// The white target: a ring of radius 0.004 and 0.008 around D65, and a dot where the screen's white sits.
fn white_target(a: &Analysis, goal_uv: [f64; 2]) -> String {
    let scale = 60.0 / 0.02; // the picture edge is 0.02 in u'v'
    let dx = ((a.white_uv[0] - goal_uv[0]) * scale).clamp(-58.0, 58.0);
    let dy = (-(a.white_uv[1] - goal_uv[1]) * scale).clamp(-58.0, 58.0);
    format!(
        r#"<svg class="target" viewBox="-60 -60 120 120" role="img" aria-label="Where white sits against the goal: {:.4} away"><circle r="48" class="ring"/><circle r="24" class="ring"/><path d="M-60 0H60M0 -60V60" class="axis"/><circle r="3" class="goal"/><circle cx="{dx:.1}" cy="{dy:.1}" r="5" class="dot"/></svg>"#,
        crate::solve::uv_distance(a.white_uv, goal_uv)
    )
}

/// The goal white of a screen in u'v': D65 unless it was matched to another white.
fn goal_uv_of(d: &DisplayResult) -> [f64; 2] {
    d.goal_xy
        .map_or(crate::solve::D65_UV, crate::solve::uv_from_xy)
}

/// Gamma per grey step, with the average as a line.
fn tone_chart(a: &Analysis) -> String {
    if a.gamma_steps.len() < 2 {
        return String::new();
    }
    let (lo, hi) = (1.6, 2.8);
    let y = |g: f64| 100.0 - 100.0 * ((g - lo) / (hi - lo)).clamp(0.0, 1.0);
    let pts: Vec<String> = a
        .gamma_steps
        .iter()
        .map(|(p, g)| format!("{:.1},{:.1}", (p - 10.0) / 80.0 * 200.0 + 10.0, y(*g)))
        .collect();
    let mut s = String::from(
        r#"<svg class="tone" viewBox="0 0 220 110" role="img" aria-label="Gamma at each grey step">"#,
    );
    let _ = write!(
        s,
        r#"<line x1="10" x2="210" y1="{0:.1}" y2="{0:.1}" class="axis"/>"#,
        y(a.gamma_avg)
    );
    let _ = write!(s, r#"<polyline points="{}" class="curve"/>"#, pts.join(" "));
    s.push_str("</svg>");
    s
}

fn row(label: &str, value: &str) -> String {
    format!(
        "<div class=\"row\"><dt>{}</dt><dd>{}</dd></div>",
        esc(label),
        esc(value)
    )
}

fn numbers(a: &Analysis, goal_uv: [f64; 2]) -> String {
    let (label, dist) = if goal_uv == crate::solve::D65_UV {
        ("Distance from D65", a.duv)
    } else {
        (
            "Distance from the goal white",
            crate::solve::uv_distance(a.white_uv, goal_uv),
        )
    };
    let mut s = String::from("<dl>");
    s.push_str(&row(
        "White brightness",
        &format!("{:.0} cd/m2", a.white_nits),
    ));
    s.push_str(&row(
        "White colour",
        &format!(
            "{:.0} K, xy {:.4}, {:.4}",
            a.cct_k, a.white_xy[0], a.white_xy[1]
        ),
    ));
    s.push_str(&row(label, &format!("{dist:.4} (du'v')")));
    s.push_str(&row(
        "Tone curve (gamma)",
        &format!("{:.2} on average", a.gamma_avg),
    ));
    s.push_str(&row("Black", &format!("{:.3} cd/m2", a.black_nits)));
    s.push_str(&row(
        "Contrast",
        &a.contrast
            .map_or_else(|| "Perfect black".to_string(), |c| format!("{c:.0} : 1")),
    ));
    if let Some(p) = a.srgb_area_pct {
        s.push_str(&row("Colour range", &format!("{p:.0} % of sRGB (area)")));
    }
    s.push_str("</dl>");
    s
}

/// The words of one check, with its value and limit.
fn check_words(c: &crate::validate::Check) -> (String, String) {
    match c.id.as_str() {
        "white" => (
            "White colour".into(),
            format!("{:.4} du'v' from the goal (limit {:.4})", c.value, c.limit),
        ),
        "brightness" => (
            "Brightness".into(),
            format!("{:.1} % from the goal (limit {:.0} %)", c.value, c.limit),
        ),
        "tone_avg" => (
            "Tone curve, average".into(),
            format!("{:.1} L* from the curve (limit {:.1})", c.value, c.limit),
        ),
        "tone_worst" => (
            "Tone curve, worst step".into(),
            format!("{:.1} L* from the curve (limit {:.1})", c.value, c.limit),
        ),
        "range" => (
            "Colour range".into(),
            format!(
                "{:.0} % of the reference's (at least {:.0} %)",
                c.value * 100.0,
                c.limit * 100.0
            ),
        ),
        other => (
            other.to_string(),
            format!("{:.2} (limit {:.2})", c.value, c.limit),
        ),
    }
}

fn validation_section(v: &crate::validate::Validation) -> String {
    let (class, icon, words) = if v.pass {
        ("good", "\u{2713}", "PASS: every check is inside its limit")
    } else {
        (
            "bad",
            "\u{2715}",
            "FAIL: at least one check is outside its limit",
        )
    };
    let mut s = format!(
        "<h3>Check</h3><p class=\"status {class}\"><span aria-hidden=\"true\">{icon}</span> {words}</p><dl>"
    );
    for c in &v.checks {
        let (l, val) = check_words(c);
        let mark = if c.pass { "\u{2713} " } else { "\u{2715} " };
        s.push_str(&row(&format!("{mark}{l}"), &val));
    }
    s.push_str("</dl>");
    s
}

fn evenness_section(e: &crate::uniformity::Summary) -> String {
    use crate::uniformity::Band;
    let mut s = String::from("<h3>Evenness</h3>");
    let (class, icon, words) = if e.pass {
        (
            "good",
            "\u{2713}",
            "Even: every point is within 10 % and 0.004 of the centre",
        )
    } else {
        (
            "bad",
            "\u{2715}",
            "Not even everywhere: see the marked points",
        )
    };
    let _ = write!(
        s,
        "<p class=\"status {class}\"><span aria-hidden=\"true\">{icon}</span> {words}</p><table><tbody>"
    );
    for r in 0..e.size {
        s.push_str("<tr>");
        for c in 0..e.size {
            if let Some(p) = e.points.get(r * e.size + c) {
                let lum = if p.white_lum_pct.abs() >= p.grey_lum_pct.abs() {
                    p.white_lum_pct
                } else {
                    p.grey_lum_pct
                };
                let mark = match p.band {
                    Band::Good => "\u{2713}",
                    Band::Fair => "\u{2022}",
                    Band::Poor => "\u{2715}",
                };
                let _ = write!(s, "<td class=\"num\">{mark} {lum:+.0} %</td>");
            }
        }
        s.push_str("</tr>");
    }
    s.push_str("</tbody></table>");
    let _ = write!(
        s,
        "<dl>{}{}</dl>",
        row(
            "Worst brightness difference",
            &format!("{:.1} %", e.worst_lum_pct)
        ),
        row(
            "Worst colour difference",
            &format!("{:.4} du'v'", e.worst_duv)
        ),
    );
    s
}

fn display_section(d: &DisplayResult) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "<section><h2>{}</h2><p class=\"muted\">{}</p>",
        esc(&d.name),
        esc(&d.target)
    );
    if let Some(m) = &d.matched_to {
        let _ = write!(s, "<p class=\"match\"><b>Matched to:</b> {}</p>", esc(m));
    }
    if let Some(a) = d.after.as_ref().or(d.before.as_ref()) {
        let (class, icon, words) =
            white_verdict(crate::solve::uv_distance(a.white_uv, goal_uv_of(d)));
        let when = if d.after.is_some() { "After" } else { "Before" };
        let _ = write!(
            s,
            "<div class=\"hero\">{}<div><p class=\"status {class}\"><span aria-hidden=\"true\">{icon}</span> {words}</p><p class=\"muted\">{when}: {:.0} K, {:.0} cd/m2</p></div></div>",
            white_target(a, goal_uv_of(d)),
            a.cct_k,
            a.white_nits
        );
        s.push_str(&tone_chart(a));
    }
    for (title, a) in [("Before", &d.before), ("After", &d.after)] {
        if let Some(a) = a {
            let _ = write!(s, "<h3>{title}</h3>{}", numbers(a, goal_uv_of(d)));
        }
    }
    if let Some(v) = &d.validation {
        s.push_str(&validation_section(v));
    }
    if d.gamut_chart
        && let Some(a) = d.after.as_ref().or(d.before.as_ref())
        && let Ok(cfg) = crate::gamut::config()
        && let Some(g) = crate::gamut::section(&cfg, a.primaries, a.white_uv)
    {
        s.push_str(&g);
    }
    if let Some(m) = &d.meter {
        let (class, icon) = if m.pass {
            ("good", "\u{2713}")
        } else {
            ("bad", "\u{2715}")
        };
        let words = if m.pass {
            "The colorimeter and the screen agree with the saved reference"
        } else {
            "The colorimeter or the screen has changed since the reference was saved"
        };
        let _ = write!(
            s,
            "<h3>Colorimeter check</h3><p class=\"status {class}\"><span aria-hidden=\"true\">{icon}</span> {words}</p><dl>{}{}</dl>",
            row(
                "White colour off by",
                &format!("{:.4} (du'v', limit {:.4})", m.duv, m.max_duv)
            ),
            row(
                "Brightness off by",
                &format!("{:.1} % (limit {:.0} %)", m.nits_pct, m.max_nits_pct)
            ),
        );
    }
    if let Some(e) = &d.evenness {
        s.push_str(&evenness_section(e));
    }
    if let Some(dr) = &d.drift {
        let _ = write!(s, "<p><b>Since last time:</b> {}</p>", esc(dr));
    }
    if !d.changes.is_empty() {
        s.push_str(
            "<h3>What was changed</h3><table><tr><th>Setting</th><th>Was</th><th>Now</th></tr>",
        );
        for c in &d.changes {
            let _ = write!(
                s,
                "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                esc(&c.what),
                esc(&c.old),
                esc(&c.new)
            );
        }
        s.push_str("</table>");
    }
    if !d.notes.is_empty() {
        s.push_str("<h3>Notes</h3><ul>");
        for n in &d.notes {
            let _ = write!(s, "<li>{}</li>", esc(n));
        }
        s.push_str("</ul>");
    }
    if let Some(a) = d.after.as_ref().or(d.before.as_ref()) {
        s.push_str("<details><summary>Technical details</summary><dl>");
        s.push_str(&row("Monitor id", &d.monitor_id));
        if let Some(o) = &d.observer {
            s.push_str(&row("Observer", o));
        }
        if let Some(c) = &d.correction {
            s.push_str(&row("Correction", c));
        }
        for (p, g) in &a.gamma_steps {
            s.push_str(&row(&format!("Gamma at {p:.0} %"), &format!("{g:.2}")));
        }
        if let Some(pr) = a.primaries {
            for (n, p) in ["Red", "Green", "Blue"].iter().zip(pr) {
                s.push_str(&row(
                    &format!("{n} primary xy"),
                    &format!("{:.4}, {:.4}", p[0], p[1]),
                ));
            }
        }
        s.push_str("</dl></details>");
    }
    s.push_str("</section>");
    s
}

const CSS: &str = r#":root{--bg:#f5f5f5;--fg:#1a1a1a;--muted:#5c5c5c;--line:#d4d4d4;--accent:#1d5fbf;--good:#1a7f37;--bad:#c62828}
@media (prefers-color-scheme:dark){:root{--bg:#141414;--fg:#ececec;--muted:#a3a3a3;--line:#3a3a3a;--accent:#6ea8fe;--good:#56d364;--bad:#ff7b72}}
*{box-sizing:border-box}
body{margin:0;padding:16px;background:var(--bg);color:var(--fg);font:18px/1.5 Inter,system-ui,-apple-system,"Segoe UI",sans-serif}
main{max-width:640px;margin:0 auto}
h1{font-size:32px;line-height:1.2;margin:8px 0}
h2{font-size:24px;margin:32px 0 4px;border-top:1px solid var(--line);padding-top:24px}
h3{font-size:18px;margin:24px 0 4px}
.muted{color:var(--muted);margin:4px 0}
.hero{display:flex;gap:16px;align-items:center;margin:16px 0}
.target{width:120px;height:120px;flex:none}
.ring{fill:none;stroke:var(--line);stroke-width:1}
.axis{stroke:var(--line);stroke-width:1;fill:none}
.goal{fill:var(--fg)}
.dot{fill:var(--accent)}
.tone{width:100%;max-width:440px;height:auto}
.curve{fill:none;stroke:var(--accent);stroke-width:2}
.gamut{width:100%;max-width:440px;height:auto;display:block;margin:8px 0}
.locus{fill:none;stroke:var(--muted);stroke-width:1.5}
.std{fill:none;stroke-width:1.5}
.std0{stroke:var(--muted)}
.std1{stroke:var(--fg);stroke-dasharray:6 3}
.std2{stroke:var(--muted);stroke-dasharray:2 3}
.meas{fill:var(--accent);fill-opacity:.18;stroke:var(--accent);stroke-width:2.5}
.wp{fill:var(--fg)}
.key{list-style:none;padding:0;margin:0;display:flex;flex-wrap:wrap;gap:4px 16px}
.key li{display:flex;align-items:center;gap:6px;font-size:16px}
.sw{display:inline-block;width:22px;height:0;border-top:3px solid var(--muted)}
.sw.std1{border-top:3px dashed var(--fg)}
.sw.std2{border-top:3px dotted var(--muted)}
.sw.meas{border-top:4px solid var(--accent);background:none}
.status{font-weight:600;margin:0}
.good{color:var(--good)}.bad{color:var(--bad)}.fair{color:var(--fg)}
dl{margin:0}
.row{display:flex;justify-content:space-between;gap:16px;padding:8px 0;border-bottom:1px solid var(--line)}
dt{color:var(--muted)}dd{margin:0;text-align:right;font-family:"JetBrains Mono",ui-monospace,Menlo,Consolas,monospace;font-size:16px}
table{width:100%;border-collapse:collapse}
th,td{text-align:left;padding:8px 4px;border-bottom:1px solid var(--line)}
.num{font-family:"JetBrains Mono",ui-monospace,Menlo,Consolas,monospace;font-size:16px}
summary{cursor:pointer;margin-top:24px;color:var(--accent)}
"#;

/// Render the whole report page.
pub fn render(a: &Assessment) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\"><title>Monitor report</title><style>{CSS}</style></head><body><main><h1>Monitor report</h1><p class=\"muted\">{} \u{b7} Monitor Calibrator {}</p>",
        esc(&a.created),
        esc(&a.app_version)
    );
    for d in &a.displays {
        s.push_str(&display_section(d));
    }
    s.push_str("</main></body></html>\n");
    s
}
