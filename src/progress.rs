//! Turns the output lines of a long `dispcal` run into a stage, a count and a fraction for the progress screen.
//! The stage rules live in `data/pipeline.toml`; the format was read from a real run
//! (`reference/calibration/x50-srgb-bt1886.dispcal.log`): `patch 12 of 128` lines, one per reading.

use crate::data::StageRule;

#[derive(Debug, Clone, Default)]
pub struct Progress {
    /// Text key of the stage being run (`stage_white`, `stage_tone`, ...).
    pub stage: String,
    pub readings: u32,
    /// 0.0 to 1.0. Never reaches 1.0 until the run says it is finished.
    pub fraction: f32,
    /// Reading the tool reported last, for example `Brightness error = -0.1 cd/m^2`.
    pub note: String,
}

pub struct Tracker<'a> {
    rules: &'a [StageRule],
    expected: u32,
    done: u32,
    next_rule: usize,
    progress: Progress,
}

/// `patch 12 of 128` -> (12, 128).
pub fn parse_patch_line(line: &str) -> Option<(u32, u32)> {
    let rest = line.trim().strip_prefix("patch ")?;
    let (n, m) = rest.split_once(" of ")?;
    Some((n.trim().parse().ok()?, m.trim().parse().ok()?))
}

impl<'a> Tracker<'a> {
    pub fn new(rules: &'a [StageRule], expected: u32) -> Tracker<'a> {
        Tracker {
            rules,
            expected: expected.max(1),
            done: 0,
            next_rule: 0,
            progress: Progress {
                stage: "stage_start".to_string(),
                ..Default::default()
            },
        }
    }

    /// Feed one output line; returns the new state when something changed.
    pub fn feed(&mut self, line: &str) -> Option<Progress> {
        let mut changed = false;
        if parse_patch_line(line).is_some() {
            self.done += 1;
            // Past the guess: creep towards the end instead of freezing.
            let done = f64::from(self.done);
            let exp = f64::from(self.expected);
            let f = if done < exp * 0.97 {
                done / exp
            } else {
                0.97 + 0.03 * (1.0 - (-(done - exp * 0.97) / exp).exp())
            };
            self.progress.readings = self.done;
            self.progress.fraction = f as f32;
            changed = true;
        }
        // Stages only move forward, so a repeated line cannot send the screen back.
        if let Some(i) =
            (self.next_rule..self.rules.len()).find(|&i| line.contains(&self.rules[i].contains))
        {
            self.next_rule = i + 1;
            self.progress.stage = self.rules[i].key.clone();
            changed = true;
        }
        for key in [
            "Brightness error",
            "White point error",
            "Average neutral error",
        ] {
            if line.starts_with(key) {
                self.progress.note = line.trim().to_string();
                changed = true;
            }
        }
        changed.then(|| self.progress.clone())
    }
}
