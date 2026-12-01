//! The room's light, read with the colorimeter's diffuser (`spotread -a`), and what target it suggests. The bands, the
//! colorimeters that carry the diffuser and the screens whose tone curve cannot follow the room are in
//! `data/ambient.toml`.

use crate::{argyll, data::read_toml, paths};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Deserialize)]
pub struct Band {
    pub max_lux: f64,
    pub target: String,
    pub label_key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fixed {
    pub computer_contains: String,
    pub target: String,
    pub note_key: String,
}

/// A screen whose tone curve is set by its kind (`[[tone]]` in `data/ambient.toml`).
#[derive(Debug, Clone, Deserialize)]
pub struct ToneRule {
    /// A built-in screen of this computer ("MacBook Air").
    #[serde(default)]
    pub computer_contains: String,
    /// Every screen on a computer running this operating system ("macos"), whatever the screen.
    #[serde(default)]
    pub host: Option<String>,
    /// The rule applies to a curve steeper than this (BT.1886 counts at any gamma).
    pub above_gamma: f64,
    pub power: f64,
    pub note_key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub tone: Vec<ToneRule>,
    pub instruments: Vec<String>,
    pub marker: String,
    pub unit: String,
    pub band: Vec<Band>,
    #[serde(default)]
    pub fixed: Vec<Fixed>,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("ambient.toml"))
}

impl Config {
    /// The tone rule that applies to a screen of this computer ("MacBook Air Apple M5"; empty for an external screen)
    /// with this curve, if any: the power curve to use instead and the note key that says why.
    pub fn tone_for(&self, computer: &str, bt1886: bool, gamma: f64) -> Option<&ToneRule> {
        self.tone.iter().find(|r| {
            let here = (!r.computer_contains.is_empty()
                && computer.contains(r.computer_contains.as_str()))
                || r.host.as_deref() == Some(std::env::consts::OS);
            here && (bt1886 || gamma > r.above_gamma) && !(gamma <= r.power + 1e-9 && !bt1886)
        })
    }

    /// Whether the colorimeter named by Argyll has the ambient diffuser.
    pub fn supported(&self, instrument: &str) -> bool {
        let t = instrument.to_lowercase();
        self.instruments.iter().any(|i| t.contains(i.as_str()))
    }

    /// The band a reading falls in.
    pub fn band(&self, lux: f64) -> Option<&Band> {
        self.band
            .iter()
            .find(|b| lux <= b.max_lux)
            .or(self.band.last())
    }

    /// The target for a reading, and the note key when a screen could not follow it. `computers` are the computer
    /// names of the screens being calibrated (empty for an external screen); `bt1886` says which targets use the
    /// BT.1886 curve.
    pub fn suggest(
        &self,
        lux: f64,
        computers: &[String],
        bt1886: &dyn Fn(&str) -> bool,
    ) -> Option<(String, &Band, Option<String>)> {
        let band = self.band(lux)?;
        if bt1886(&band.target)
            && let Some(f) = self.fixed.iter().find(|f| {
                computers
                    .iter()
                    .any(|c| c.contains(f.computer_contains.as_str()))
            })
        {
            return Some((f.target.clone(), band, Some(f.note_key.clone())));
        }
        Some((band.target.clone(), band, None))
    }

    /// The lux figure in the tool's output: the number after the marker, only when the unit follows it. A line with
    /// no unit is a screen-style reading (the instrument has no ambient mode) and is not a room reading.
    pub fn parse_lux(&self, lines: &[String]) -> Option<f64> {
        lines.iter().find_map(|l| {
            let at = l.find(self.marker.as_str())?;
            let rest = l[at + self.marker.len()..].trim_start_matches([' ', '=', ':']);
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let after = rest[num.len()..].trim_start();
            after
                .to_lowercase()
                .starts_with(&self.unit.to_lowercase())
                .then(|| num.parse().ok())
                .flatten()
        })
    }
}

/// One room reading with `spotread -a`, in lux. The person holds the colorimeter with its diffuser toward the room.
pub fn read(instrument: u32, cfg: &Config, cancel: &AtomicBool) -> Result<f64> {
    let args = [
        format!("-c{instrument}"),
        "-a".to_string(),
        "-O".to_string(),
    ];
    let r = argyll::run_with("spotread", &args, 4, Some(cancel), |_| {})?;
    match cfg.parse_lux(&r.lines) {
        Some(l) if l >= 0.0 => Ok(l),
        _ => bail!("the colorimeter did not measure the room: it gave no light level in lux"),
    }
}

/// `ambient` command: the bands, and what a reading would suggest. Reads the data file only.
pub fn describe(lux: Option<f64>, computer: Option<&str>) -> Result<()> {
    let cfg = config()?;
    for b in &cfg.band {
        println!("up to {:>9.0} lux: {}", b.max_lux, b.target);
    }
    let t = crate::data::targets()?;
    if let Some(l) = lux {
        let comp: Vec<String> = computer.map(str::to_string).into_iter().collect();
        let is_bt = |k: &str| t.get(k).is_some_and(|x| x.curve == "bt1886");
        let (key, band, note) = cfg
            .suggest(l, &comp, &is_bt)
            .context("no band in the data file")?;
        println!(
            "{l} lux falls in the band up to {} lux: target {key}{}",
            band.max_lux,
            note.map(|n| format!(" ({n})")).unwrap_or_default()
        );
    }
    Ok(())
}
