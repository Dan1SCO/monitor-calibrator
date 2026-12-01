//! The HTML report of `verdict::Page`: one self-contained file, one phone-width column, light, dark and print.

use crate::{
    analyse::Analysis,
    verdict::{self, AimSpec, Mark, Page, Stat, Visual},
};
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
    #[serde(default)]
    pub validation: Option<crate::validate::Validation>,
    #[serde(default)]
    pub evenness: Option<crate::uniformity::Summary>,
    #[serde(default)]
    pub meter: Option<crate::validate::SelfCheck>,
    /// The observer the readings were worked out with (its label) and the correction file used, in words.
    #[serde(default)]
    pub observer: Option<String>,
    #[serde(default)]
    pub correction: Option<String>,
    /// False for readings made with another observer: the chart's locus is CIE 1931 and would not belong to them.
    #[serde(default = "yes")]
    pub gamut_chart: bool,
    /// What the screen was aimed at; the report's verdicts are worked out against it.
    #[serde(default)]
    pub aim: Option<AimSpec>,
    /// The installed profile's name, for "What we did".
    #[serde(default)]
    pub profile: Option<String>,
    /// How the before was taken, when it was not the kit's own hang-step reading.
    #[serde(default)]
    pub before_note: Option<String>,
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

impl Assessment {
    /// An assessment dated now, by this build.
    pub fn now(displays: Vec<DisplayResult>) -> Assessment {
        Assessment {
            created: crate::results::timestamp(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            displays,
        }
    }
}

impl DisplayResult {
    /// One screen measured as found: a before, nothing changed.
    pub fn as_found(
        name: &str,
        target: String,
        before: Analysis,
        aim: AimSpec,
        correction: Option<String>,
    ) -> DisplayResult {
        DisplayResult {
            name: name.to_string(),
            monitor_id: crate::results::safe_name(name),
            target,
            before: Some(before),
            after: None,
            changes: vec![],
            matched_to: None,
            notes: vec![],
            drift: None,
            goal_xy: None,
            validation: None,
            evenness: None,
            meter: None,
            observer: None,
            correction,
            gamut_chart: true,
            aim: Some(aim),
            profile: None,
            before_note: None,
        }
    }

    /// The aim, or D65 with a 2.2 curve for a result saved before the aim was kept.
    pub fn aim_or_default(&self) -> AimSpec {
        self.aim.clone().unwrap_or_else(|| AimSpec {
            title: String::new(),
            note: None,
            white_xy: self.goal_xy.unwrap_or(crate::solve::D65_XY),
            curve: "power".into(),
            gamma: Some(2.2),
            nits: None,
        })
    }

    pub fn page(&self, cfg: &verdict::Config, gamut: Option<&crate::gamut::Config>) -> Page {
        let aim = self.aim_or_default();
        verdict::build(
            cfg,
            &verdict::Input {
                before: self.before.as_ref(),
                after: self.after.as_ref(),
                aim: &aim,
                changes: &self.changes,
                profile: self.profile.as_deref(),
                evenness: self.evenness.as_ref(),
                gamut: gamut.filter(|_| self.gamut_chart),
            },
        )
    }
}

fn row(label: &str, value: &str) -> String {
    format!(
        "<tr><th scope=\"row\">{}</th><td>{}</td></tr>",
        esc(label),
        esc(value)
    )
}

fn mark_html(m: Mark) -> (&'static str, &'static str, &'static str) {
    match m {
        Mark::Good => ("good", "\u{2713}", "Good"),
        Mark::Fair => ("fair", "\u{25cb}", "Close"),
        Mark::Bad => ("bad", "!", "Off"),
        Mark::Info => ("info", "i", "Note"),
    }
}

/// The before row (named `first`) and the after row, each only when measured, with its class: `was` or `now`.
fn before_after<T>(
    cfg: &verdict::Config,
    first: &str,
    before: Option<T>,
    after: Option<T>,
) -> Vec<(String, T, &'static str)> {
    [
        before.map(|b| (first.to_string(), b, "was")),
        after.map(|a| (cfg.word("after"), a, "now")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// An error on a line, the "can't see" zone shaded, before as a ring and after as a dot.
fn scale_svg(
    cfg: &verdict::Config,
    first: &str,
    before: Option<f64>,
    after: Option<f64>,
    unseen: f64,
    max: f64,
) -> String {
    let (x0, x1) = (8.0, 312.0);
    let x = |v: f64| x0 + (x1 - x0) * (v / max).clamp(0.0, 1.0);
    let mut s = format!(
        r#"<svg class="viz" viewBox="0 0 320 64" role="img" aria-label="{}: {}"><rect x="{x0}" y="22" width="{:.1}" height="12" class="zone"/><line x1="{x0}" x2="{x1}" y1="28" y2="28" class="track"/><text x="{x0}" y="52" class="t">{}</text>"#,
        esc(&cfg.word("unseen_zone")),
        esc(&format!(
            "{} {}, {} {}",
            first,
            before.map_or("-".into(), |v| format!("{v:.1}")),
            cfg.word("after"),
            after.map_or("-".into(), |v| format!("{v:.1}"))
        )),
        x(unseen) - x0,
        esc(&cfg.word("unseen_zone")),
    );
    for (label, v, class) in before_after(cfg, first, before, after) {
        let _ = write!(
            s,
            r#"<circle cx="{:.1}" cy="28" r="6" class="{class}"/><text x="{:.1}" y="14" text-anchor="middle" class="t">{}</text>"#,
            x(v),
            x(v),
            esc(&label)
        );
    }
    s.push_str("</svg>");
    s
}

/// Grey steps as the screen showed them, the goal's row first.
fn ramp_svg(
    cfg: &verdict::Config,
    first: &str,
    goal: &[f64],
    before: Option<&Vec<f64>>,
    after: Option<&Vec<f64>>,
) -> String {
    let mut rows = vec![(cfg.stat_word("tone", "ramp_target"), goal)];
    for (label, vals, _) in before_after(
        cfg,
        first,
        before.map(Vec::as_slice),
        after.map(Vec::as_slice),
    ) {
        rows.push((label, vals));
    }
    let h = rows.len() as f64 * 30.0;
    let mut s = format!(
        r#"<svg class="viz" viewBox="0 0 320 {h:.0}" role="img" aria-label="Grey steps from black to white, the goal and as measured">"#
    );
    for (r, (label, vals)) in rows.iter().enumerate() {
        let y = r as f64 * 30.0;
        let _ = write!(
            s,
            r#"<text x="0" y="{:.0}" class="t">{}</text>"#,
            y + 17.0,
            esc(label)
        );
        let w = 256.0 / vals.len().max(1) as f64;
        for (i, v) in vals.iter().enumerate() {
            let g = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let _ = write!(
                s,
                r##"<rect x="{:.1}" y="{:.0}" width="{:.1}" height="24" fill="#{g:02x}{g:02x}{g:02x}"/>"##,
                64.0 + i as f64 * w,
                y,
                w + 0.5
            );
        }
    }
    s.push_str("</svg>");
    s
}

fn bars_svg(
    cfg: &verdict::Config,
    first: &str,
    before: Option<f64>,
    after: Option<f64>,
    goal: Option<f64>,
) -> String {
    let max = [before, after, goal]
        .into_iter()
        .flatten()
        .fold(1.0, f64::max)
        * 1.1;
    let w = |v: f64| 240.0 * v / max;
    let rows = before_after(cfg, first, before, after);
    let h = rows.len() as f64 * 28.0 + 18.0;
    let mut s = format!(
        r#"<svg class="viz" viewBox="0 0 320 {h:.0}" role="img" aria-label="Brightness before and after against the goal">"#
    );
    for (r, (label, v, class)) in rows.iter().enumerate() {
        let y = r as f64 * 28.0;
        let _ = write!(
            s,
            r#"<text x="0" y="{:.0}" class="t">{}</text><rect x="64" y="{:.0}" width="{:.1}" height="18" class="bar{class}"/><text x="{:.1}" y="{:.0}" class="t">{v:.0}</text>"#,
            y + 14.0,
            esc(label),
            y + 1.0,
            w(*v),
            70.0 + w(*v),
            y + 14.0
        );
    }
    if let Some(g) = goal {
        let gx = 64.0 + w(g);
        let _ = write!(
            s,
            r#"<line x1="{gx:.1}" x2="{gx:.1}" y1="0" y2="{:.0}" class="goal"/><text x="{gx:.1}" y="{:.0}" text-anchor="middle" class="t">{} {}</text>"#,
            h - 16.0,
            h - 2.0,
            esc(&cfg.word("goal")),
            verdict::goal_nits(g)
        );
    }
    s.push_str("</svg>");
    s
}

fn stat_html(
    cfg: &verdict::Config,
    gamut: Option<&crate::gamut::Config>,
    st: &Stat,
    has_after: bool,
    level: u8,
) -> String {
    let (class, icon, word) = mark_html(st.mark);
    let mut s = format!(
        "<article class=\"stat\"><h{level} class=\"st\">{}</h{level}><p class=\"explain\">{}</p>",
        esc(&st.label),
        esc(&st.explain)
    );
    let cell = |k: &str, v: &Option<String>| {
        v.as_ref().map(|v| {
            format!(
                "<div><span class=\"k\">{}</span><span class=\"v\">{}</span></div>",
                esc(k),
                esc(v)
            )
        })
    };
    let first = if has_after {
        cfg.word("before")
    } else {
        cfg.word("now")
    };
    let cells: Vec<String> = [
        cell(&first, &st.before),
        cell(&cfg.word("after"), &st.after),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !cells.is_empty() {
        let _ = write!(s, "<div class=\"ba\">{}</div>", cells.concat());
    }
    let _ = write!(
        s,
        "<p class=\"verdict {class}\"><span class=\"mark\" role=\"img\" aria-label=\"{word}\">{icon}</span>{}</p>",
        esc(&st.line)
    );
    match &st.visual {
        Visual::Scale {
            before,
            after,
            unseen,
            max,
        } => s.push_str(&scale_svg(cfg, &first, *before, *after, *unseen, *max)),
        Visual::Ramp {
            goal,
            before,
            after,
        } if !goal.is_empty() => s.push_str(&ramp_svg(
            cfg,
            &first,
            goal,
            before.as_ref(),
            after.as_ref(),
        )),
        Visual::Bars {
            before,
            after,
            goal,
        } => s.push_str(&bars_svg(cfg, &first, *before, *after, *goal)),
        Visual::Gamut {
            primaries,
            white_uv,
        } => {
            if let Some(g) = gamut {
                s.push_str(&crate::gamut::svg(g, Some(*primaries), *white_uv));
                s.push_str("<ul class=\"key\"><li><span class=\"sw meas\"></span>This screen</li>");
                for (i, stdd) in g.standard.iter().enumerate() {
                    let _ = write!(
                        s,
                        "<li><span class=\"sw std{i}\"></span>{}</li>",
                        esc(&stdd.label)
                    );
                }
                s.push_str("</ul>");
            }
        }
        _ => {}
    }
    s.push_str("</article>");
    s
}

/// One screen's part. With `own_heading` false the page's h1 already names the screen.
fn screen_html(
    cfg: &verdict::Config,
    gamut: Option<&crate::gamut::Config>,
    d: &DisplayResult,
    index: Option<usize>,
) -> String {
    let page = d.page(cfg, gamut);
    let aim = d.aim_or_default();
    // The id is the screen's place on the page: the monitor id carries its serial, and reports get shared.
    let mut s = match index {
        Some(n) => format!(
            "<section class=\"screen\" aria-labelledby=\"s-{n}\"><h2 id=\"s-{n}\">{}</h2>",
            esc(&d.name)
        ),
        None => format!("<section class=\"screen\" aria-label=\"{}\">", esc(&d.name)),
    };
    let level = if index.is_some() { 3 } else { 2 };
    let goal = match &aim.note {
        Some(n) if !aim.title.is_empty() => format!("{}. {n}", aim.title),
        _ => d.target.clone(),
    };
    let _ = write!(
        s,
        "<p class=\"muted\">{}</p>",
        esc(&verdict::fill(&cfg.word("target"), &[("target", goal)]))
    );
    if !page.headline.is_empty() {
        let _ = write!(s, "<p class=\"headline\">{}</p>", esc(&page.headline));
    }
    if page.score_before.is_some() || page.score_after.is_some() {
        let num = |v: Option<u32>, class: &str| {
            v.map(|v| format!("<span class=\"{class}\">{v}</span>"))
                .unwrap_or_default()
        };
        let arrow = if page.score_before.is_some() && page.score_after.is_some() {
            "<span class=\"to\" aria-label=\"to\">\u{2192}</span>"
        } else {
            ""
        };
        let first = if page.score_after.is_some() {
            "was"
        } else {
            "now"
        };
        let _ = write!(
            s,
            "<div class=\"score\"><p class=\"k\">{}</p><p class=\"nums\">{}{arrow}{}<span class=\"of\">{}</span><span class=\"band\">{}</span></p><p class=\"muted small\">{}</p></div>",
            esc(&cfg.word("score")),
            num(page.score_before, first),
            num(page.score_after, "now"),
            esc(&cfg.word("out_of")),
            esc(&page.score_band),
            esc(&page.score_explain)
        );
    }
    if page.has_after {
        let _ = write!(
            s,
            "<p class=\"muted small\">{}</p>",
            esc(&d
                .before_note
                .clone()
                .unwrap_or_else(|| cfg.word("before_note")))
        );
    } else {
        let _ = write!(
            s,
            "<p class=\"muted\">{}</p>",
            esc(&cfg.word("before_only_note"))
        );
    }
    for st in &page.stats {
        s.push_str(&stat_html(cfg, gamut, st, page.has_after, level));
    }
    list_html(
        &mut s,
        level,
        &cfg.word("did_title"),
        "<ul class=\"did\">",
        &page.did,
    );
    list_html(
        &mut s,
        level,
        &cfg.word("cannot_title"),
        "<ul>",
        &page.cannot,
    );
    for n in &d.notes {
        let _ = write!(s, "<p class=\"muted\">{}</p>", esc(n));
    }
    if let Some(dr) = &d.drift {
        let _ = write!(s, "<p class=\"muted\">{}</p>", esc(dr));
    }
    let _ = write!(
        s,
        "<details><summary>{}</summary><p class=\"muted\">{}</p><table>",
        esc(&cfg.word("curious_title")),
        esc(&cfg.word("curious_intro"))
    );
    s.push_str(&row(&cfg.word("goal_numbers"), &d.target));
    for st in &page.stats {
        for (k, v) in &st.fold {
            s.push_str(&row(&format!("{}: {k}", st.label), v));
        }
    }
    for (when, a) in [
        (cfg.word("before"), &d.before),
        (cfg.word("after"), &d.after),
    ] {
        if let Some(a) = a {
            s.push_str(&row(
                &format!("White xy ({when})"),
                &format!("{:.4}, {:.4}", a.white_xy[0], a.white_xy[1]),
            ));
            let steps: Vec<String> = a
                .gamma_steps
                .iter()
                .map(|(p, g)| format!("{p:.0}%: {g:.2}"))
                .collect();
            s.push_str(&row(
                &format!("Gamma per grey step ({when})"),
                &steps.join(", "),
            ));
            if let Some(pr) = a.primaries {
                for (n, p) in ["Red", "Green", "Blue"].iter().zip(pr) {
                    s.push_str(&row(
                        &format!("{n} primary xy ({when})"),
                        &format!("{:.4}, {:.4}", p[0], p[1]),
                    ));
                }
            }
        }
    }
    if let Some(v) = &d.validation {
        for c in &v.checks {
            s.push_str(&row(
                &format!("Check {} ({})", c.id, if c.pass { "pass" } else { "fail" }),
                &format!("{:.3} (limit {:.3})", c.value, c.limit),
            ));
        }
    }
    if let Some(m) = &d.meter {
        s.push_str(&row(
            &format!("Meter check ({})", if m.pass { "pass" } else { "fail" }),
            &format!("{:.4} delta u'v', {:.1}% brightness", m.duv, m.nits_pct),
        ));
    }
    if let Some(o) = &d.observer {
        s.push_str(&row("Observer", o));
    }
    if let Some(c) = &d.correction {
        s.push_str(&row("Correction", c));
    }
    s.push_str("</table></details>");
    if page.worse {
        let _ = write!(
            s,
            "<p class=\"verdict bad\"><span class=\"mark\" aria-hidden=\"true\">!</span>{}</p>",
            esc(&cfg.word("worse"))
        );
    }
    s.push_str("</section>");
    s
}

/// A titled list, left out when empty; `ul` is its opening tag.
fn list_html(s: &mut String, level: u8, title: &str, ul: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    let _ = write!(s, "<h{level} class=\"list\">{}</h{level}>{ul}", esc(title));
    for l in items {
        let _ = write!(s, "<li>{}</li>", esc(l));
    }
    s.push_str("</ul>");
}

fn css(cfg: &verdict::Config) -> String {
    let vars = |m: &str| {
        cfg.colours
            .get(m)
            .map(|c| {
                c.iter()
                    .map(|(k, v)| format!("--{k}:{v};"))
                    .collect::<String>()
            })
            .unwrap_or_default()
    };
    format!(
        ":root{{{}color-scheme:light dark}}@media (prefers-color-scheme:dark){{:root{{{}}}}}{CSS}",
        vars("light"),
        vars("dark")
    )
}

const CSS: &str = r#"
*{box-sizing:border-box}
html{-webkit-text-size-adjust:100%}
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.55 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
header,main,footer{max-width:680px;margin:0 auto;padding:0 16px}
header{padding-top:24px}
h1{font-size:28px;line-height:1.2;margin:0 0 4px;font-weight:650}
h2{font-size:22px;line-height:1.25;margin:0 0 2px;font-weight:650}
.st,h3{font-size:18px;margin:0 0 2px;font-weight:600}
.list{font-size:18px;font-weight:600;margin:28px 0 6px}
.muted{color:var(--muted);margin:4px 0}
.small{font-size:14px}
.screen{padding:24px 0 8px;border-top:1px solid var(--line);margin-top:16px}
.headline{font-size:20px;line-height:1.4;font-weight:600;margin:16px 0 8px}
.score{margin:8px 0 8px}
.score .k{margin:0;color:var(--muted);font-size:14px}
.score .nums{margin:0;font-size:48px;font-weight:650;line-height:1.1;font-variant-numeric:tabular-nums}
.score .was{color:var(--muted)}
.score .now{color:var(--accent)}
.score .to{color:var(--muted);font-size:32px;margin:0 12px;vertical-align:middle}
.score .of{color:var(--muted);font-size:20px;font-weight:500;margin-left:4px}
.score .band{font-size:18px;font-weight:600;margin-left:16px;color:var(--fg)}
.stat{padding:20px 0;border-top:1px solid var(--line)}
.stat:first-of-type{margin-top:16px}
.explain{color:var(--muted);margin:0 0 10px;font-size:15px}
.ba{display:flex;gap:32px;margin:0 0 6px}
.ba div{display:flex;flex-direction:column}
.ba .k{font-size:13px;color:var(--muted)}
.ba .v{font-size:20px;font-weight:600;font-variant-numeric:tabular-nums}
.verdict{margin:4px 0 10px;display:flex;gap:10px;align-items:flex-start}
.mark{flex:none;width:22px;height:22px;border-radius:11px;display:inline-flex;align-items:center;justify-content:center;font-size:13px;font-weight:700;border:1.5px solid currentColor;margin-top:1px}
.good .mark{color:var(--good)}.bad .mark{color:var(--bad)}.fair .mark,.info .mark{color:var(--muted)}
.viz{width:100%;max-width:420px;height:auto;display:block;margin:6px 0 0}
.viz .t{font-size:11px;fill:var(--muted)}
.zone{fill:var(--zone);stroke:var(--muted);stroke-width:1}
.track{stroke:var(--line);stroke-width:2}
.was{fill:var(--bg);stroke:var(--muted);stroke-width:2}
.now{fill:var(--accent)}
.barwas{fill:var(--muted)}
.barnow{fill:var(--accent)}
.goal{stroke:var(--fg);stroke-width:1.5;stroke-dasharray:3 3}
.gamut{width:100%;max-width:420px;height:auto;display:block;margin:8px 0}
.locus{fill:none;stroke:var(--muted);stroke-width:1.5}
.std{fill:none;stroke-width:1.5}
.std0{stroke:var(--muted)}
.std1{stroke:var(--fg);stroke-dasharray:6 3}
.std2{stroke:var(--muted);stroke-dasharray:2 3}
.meas{fill:var(--accent);fill-opacity:.18;stroke:var(--accent);stroke-width:2.5}
.wp{fill:var(--fg)}
.key{list-style:none;padding:0;margin:0;display:flex;flex-wrap:wrap;gap:4px 16px;font-size:14px}
.key li{display:flex;align-items:center;gap:6px}
.sw{display:inline-block;width:22px;height:0;border-top:3px solid var(--muted)}
.sw.std1{border-top:3px dashed var(--fg)}
.sw.std2{border-top:3px dotted var(--muted)}
.sw.meas{border-top:4px solid var(--accent)}
ul{padding-left:20px;margin:0}
li{margin:4px 0}
details{margin:24px 0 8px;border-top:1px solid var(--line);padding-top:12px}
summary{cursor:pointer;color:var(--accent);font-weight:600;min-height:44px;display:flex;align-items:center}
summary:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
table{width:100%;border-collapse:collapse;font-size:14px}
th,td{text-align:left;vertical-align:top;padding:6px 4px;border-bottom:1px solid var(--line);overflow-wrap:anywhere}
th{font-weight:500;color:var(--muted);width:55%}
td{font-variant-numeric:tabular-nums}
footer{padding:16px 16px 32px;color:var(--muted);font-size:14px}
@media print{:root{--bg:#fff;--fg:#000;--muted:#333;--line:#bbb}body{font-size:12pt}.stat{break-inside:avoid}details::details-content{content-visibility:visible;display:block}summary{display:none}}
"#;

/// Render the whole report page.
pub fn render(a: &Assessment) -> String {
    let cfg = match verdict::config() {
        Ok(c) => c,
        Err(e) => {
            return format!(
                "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Report</title></head><body><main><h1>Report</h1><p>The report's words could not be read: {}</p></main></body></html>\n",
                esc(&format!("{e:#}"))
            );
        }
    };
    let gamut = crate::gamut::config().ok();
    let any_after = a.displays.iter().any(|d| d.after.is_some());
    let title = if any_after {
        cfg.word("title_after")
    } else {
        cfg.word("title_before")
    };
    let names: Vec<&str> = a.displays.iter().map(|d| d.name.as_str()).collect();
    let one = a.displays.len() == 1;
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}: {}, {}</title><style>{}</style></head><body><header><h1>{}</h1><p class=\"muted\">{}, {}</p></header><main>",
        esc(&names.join(", ")),
        esc(&title),
        esc(&a.created),
        css(&cfg),
        esc(if one { names[0] } else { &title }),
        esc(&title),
        esc(&a.created),
    );
    for (n, d) in a.displays.iter().enumerate() {
        s.push_str(&screen_html(&cfg, gamut.as_ref(), d, (!one).then_some(n)));
    }
    let _ = writeln!(
        s,
        "</main><footer><p>{}</p></footer></body></html>",
        esc(&verdict::fill(
            &cfg.word("made_by"),
            &[
                ("app", crate::PRODUCT_NAME.to_string()),
                ("version", a.app_version.clone())
            ]
        ))
    );
    s
}
