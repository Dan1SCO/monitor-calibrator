//! Picture-mode and menu guidance for a television, read from the `[tv]` section of its library file, in plain words:
//! the links are taken out of the lines people read and kept for a "where this comes from" list.

use super::config::{Config, Patterns};
use crate::library::Model;
use serde::Serialize;

/// The words that make a short bracketed note a source ("avpasion page"), from `patterns.toml`.
fn source_words() -> &'static [String] {
    static W: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        super::config::patterns()
            .map(|p| p.guide.source_words)
            .unwrap_or_default()
    })
}

/// A library line in plain words: links and bracketed sources removed, "UNVERIFIED" said as "not yet checked".
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            // The group up to its closing bracket; dropped when it holds a link.
            let mut depth = 0;
            let mut j = i;
            while j < chars.len() {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            let group: String = chars[i..=j.min(chars.len() - 1)].iter().collect();
            let low = group.to_lowercase();
            let short_source =
                group.len() < 70 && source_words().iter().any(|w| low.contains(w.as_str()));
            if group.contains("http") || group.contains("www.") || short_source {
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    let words: Vec<String> = out
        .split_whitespace()
        .filter(|w| !w.starts_with("http") && !w.starts_with("www."))
        .map(|w| {
            let t = w.trim_matches(|c: char| !c.is_alphanumeric());
            if t.eq_ignore_ascii_case("UNVERIFIED") || t.eq_ignore_ascii_case("UNCONFIRMED") {
                w.replace(t, "not yet checked")
            } else {
                w.to_string()
            }
        })
        .collect();
    words
        .join(" ")
        .replace(" ,", ",")
        .replace(" .", ".")
        .replace("( ", "(")
        .replace(" )", ")")
}

/// Every link in a library line.
pub fn links(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',')
        .filter(|w| w.starts_with("http"))
        .map(|w| w.trim_end_matches(['.', ';', ':']).to_string())
        .collect()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Line {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Guide {
    pub model: String,
    pub brand: String,
    /// The brand's id in `tv.toml`, when its network control is built.
    pub control: Option<String>,
    pub best: Option<String>,
    pub alternatives: Vec<String>,
    pub avoid: Vec<String>,
    pub lines: Vec<Line>,
    /// The white-balance menus (ids of `patterns.toml`) the TV is said to have.
    pub menus: Vec<String>,
    pub sources: Vec<String>,
    pub not_checked: Vec<String>,
}

fn s(v: &toml::Value, path: &[&str]) -> Option<String> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p)?;
    }
    cur.as_str().map(str::to_string)
}

fn list(v: &toml::Value, path: &[&str]) -> Vec<String> {
    let mut cur = v;
    for p in path {
        match cur.get(p) {
            Some(c) => cur = c,
            None => return Vec::new(),
        }
    }
    cur.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(plain)).collect())
        .unwrap_or_default()
}

/// The guidance of one television model.
pub fn guide(m: &Model, cfg: &Config, p: &Patterns) -> Guide {
    let mut g = Guide {
        model: m.model.clone(),
        brand: m.brand.clone(),
        control: cfg.brand_of(&m.brand).map(|(k, _)| k.to_string()),
        not_checked: m.unverified.iter().map(|u| plain(u)).collect(),
        sources: m.sources.clone(),
        ..Guide::default()
    };
    let Some(tv) = &m.tv else {
        return g;
    };
    let mut all_text = String::new();
    let mut add = |g: &mut Guide, label: &str, v: Option<String>| {
        if let Some(t) = v {
            all_text.push_str(&t);
            all_text.push(' ');
            for l in links(&t) {
                if !g.sources.contains(&l) {
                    g.sources.push(l);
                }
            }
            g.lines.push(Line {
                label: label.to_string(),
                text: plain(&t),
            });
        }
    };
    g.best = s(tv, &["picture_mode", "best"]).map(|t| {
        for l in links(&t) {
            g.sources.push(l);
        }
        plain(&t)
    });
    g.alternatives = list(tv, &["picture_mode", "alternatives"]);
    g.avoid = list(tv, &["picture_mode", "avoid"]);
    add(&mut g, "tv_g_path", s(tv, &["path_root"]));
    add(&mut g, "tv_g_tip", s(tv, &["picture_mode", "tip"]));
    add(&mut g, "tv_g_wb", s(tv, &["white_balance", "layout"]));
    add(&mut g, "tv_g_points", s(tv, &["white_balance", "points"]));
    add(
        &mut g,
        "tv_g_gamma",
        s(tv, &["gamma", "gamma_menu"])
            .or(s(tv, &["white_balance", "gamma_menu"]))
            .or(s(tv, &["gamma", "control"])),
    );
    add(&mut g, "tv_g_pc", s(tv, &["hdmi_pc", "label"]));
    add(&mut g, "tv_g_444", s(tv, &["hdmi_pc", "chroma_444"]));
    add(&mut g, "tv_g_caveat", s(tv, &["hdmi_pc", "caveat"]));
    add(&mut g, "tv_g_range", s(tv, &["range", "control"]));
    add(&mut g, "tv_g_range_options", s(tv, &["range", "options"]));
    add(&mut g, "tv_g_game", s(tv, &["hdmi_pc", "game_mode"]));
    for f in &m.measure_off {
        g.lines.push(Line {
            label: "tv_g_off".into(),
            text: format!(
                "{}{}",
                plain(&f.feature),
                f.osd_path
                    .as_deref()
                    .map(|p| format!(": {}", plain(p)))
                    .unwrap_or_default()
            ),
        });
    }
    let lower = all_text.to_lowercase();
    let mut menus: Vec<(&String, usize)> = p
        .menu
        .iter()
        .filter(|(_, mn)| mn.needles.iter().any(|n| lower.contains(n.as_str())))
        .map(|(id, mn)| (id, mn.points.len()))
        .collect();
    menus.sort_by_key(|x| x.1);
    g.menus = menus.into_iter().map(|(id, _)| id.clone()).collect();
    g.sources.sort();
    g.sources.dedup();
    g
}
