//! Apple's Fine-Tune Calibration helper: which screens have it, and the white to type into System Settings (Displays,
//! the preset, Fine-Tune Calibration). The model list and the digits shown are in `data/apple.toml`.

use crate::{data::read_toml, paths};
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct FineTune {
    pub models: Vec<String>,
    #[serde(default)]
    pub not_models: Vec<String>,
    #[serde(default)]
    pub needs_apple_chip: bool,
    pub xy_places: usize,
    pub nits_places: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub fine_tune: FineTune,
}

pub fn config() -> Result<Config> {
    read_toml(&paths::data_dir().join("apple.toml"))
}

impl FineTune {
    /// Whether a screen has Fine-Tune Calibration. `computer` is a built-in screen's computer ("MacBook Pro Apple M4
    /// Max"), `name` the screen's own name (an external Studio Display). The caller offers it only on a Mac.
    pub fn has(&self, computer: &str, name: &str) -> bool {
        let text = if computer.is_empty() { name } else { computer };
        let listed = self.models.iter().any(|m| text.contains(m.as_str()));
        let barred = self.not_models.iter().any(|m| text.contains(m.as_str()));
        let chip_ok =
            !self.needs_apple_chip || !computer.contains("MacBook") || computer.contains("Apple");
        listed && !barred && chip_ok
    }

    /// The three numbers as the dialog wants them: x, y and luminance.
    pub fn numbers(&self, xy: [f64; 2], nits: f64) -> [String; 3] {
        [
            format!("{:.*}", self.xy_places, xy[0]),
            format!("{:.*}", self.xy_places, xy[1]),
            format!("{:.*}", self.nits_places, nits),
        ]
    }
}
