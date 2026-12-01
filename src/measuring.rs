//! How a reading is taken: the meter lock, the line-up box and the keep-out box in pixels, what each covered screen
//! shows by panel type, the gates that decide when a reading counts, and the time a run is expected to take. Numbers
//! come from `data/measuring.toml`.

use crate::{data::read_toml, paths};
use anyhow::{Result, bail};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

#[derive(Debug, Clone, Deserialize)]
pub struct Lock {
    pub file: String,
    #[serde(default)]
    pub other_tools: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Lineup {
    pub box_mm: f64,
    pub fallback_width_share: f64,
    pub dim_after_s: u64,
    pub dim_level: f32,
    pub on_ratio_min: f64,
    pub stable_reads: usize,
    pub stable_pct: f64,
    pub countdown_s: u64,
    pub find_level: f32,
    pub find_stop_share: f64,
    pub centre_area: [f64; 2],
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Surround {
    /// The surround's grey, 0 to 1.
    pub level: f32,
    /// The few static words and the track on a covered screen, 0 to 1, always neutral grey.
    pub static_level: f32,
    /// Filled in from `[panel_safe]`: how far and how often static things creep on a self-emissive panel.
    #[serde(skip)]
    pub shift_px: u32,
    #[serde(skip)]
    pub shift_every_s: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanelSafe {
    pub self_emissive: Vec<String>,
    pub shift_px: u32,
    pub shift_every_s: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeepOut {
    pub meter_body_mm: f64,
    pub extra_mm: f64,
    pub extra_each_side: f64,
    pub patch_share_at_scale1: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Gates {
    pub white_reads: usize,
    pub white_pct: f64,
    pub end_white_pct: f64,
    pub stray_ratio: f64,
    pub stray_nits: f64,
    pub track_black_pct: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Settle {
    pub min_delay_ms: u32,
    pub mult: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Timing {
    pub seconds_per_patch: f64,
    pub calibrate_minutes: f64,
    pub own_pace_after: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub lock: Lock,
    pub lineup: Lineup,
    surround: BTreeMap<String, Surround>,
    pub panel_safe: PanelSafe,
    pub keep_out: KeepOut,
    pub gates: Gates,
    settle: BTreeMap<String, Settle>,
    pub timing: Timing,
}

/// The measuring rules, read once.
pub fn config() -> Result<&'static Config> {
    static CFG: OnceLock<Config> = OnceLock::new();
    if let Some(c) = CFG.get() {
        return Ok(c);
    }
    let c: Config = read_toml(&paths::data_dir().join("measuring.toml"))?;
    Ok(CFG.get_or_init(|| c))
}

fn px_per_mm(screen_px: u32, screen_cm: u8) -> Option<f64> {
    (screen_cm >= 5).then(|| f64::from(screen_px) / (f64::from(screen_cm) * 10.0))
}

impl Config {
    /// The surround for a panel type (the library's words, such as `qd-oled` or `wled-ips`); a TV that dims parts of
    /// the picture by itself takes `dimming-tv`. Self-emissive panels get the creep from `[panel_safe]`.
    pub fn surround(&self, panel_tech: &str, dimming_tv: bool) -> Surround {
        let key = if dimming_tv { "dimming-tv" } else { panel_tech };
        let mut s = self
            .surround
            .get(key)
            .or_else(|| self.surround.get("default"))
            .copied()
            .unwrap_or(Surround {
                level: 0.0,
                static_level: 0.08,
                shift_px: 0,
                shift_every_s: 0,
            });
        if panel_tech.is_empty()
            || self
                .panel_safe
                .self_emissive
                .iter()
                .any(|t| t == panel_tech)
        {
            s.shift_px = self.panel_safe.shift_px;
            s.shift_every_s = self.panel_safe.shift_every_s;
        }
        s
    }

    /// Argyll's settle variables for this kind of screen.
    pub fn settle_env(&self, tv: bool) -> Vec<(&'static str, String)> {
        let s = self
            .settle
            .get(if tv { "tv" } else { "default" })
            .or_else(|| self.settle.get("default"));
        s.map(|s| {
            vec![
                (
                    "ARGYLL_MIN_DISPLAY_UPDATE_DELAY_MS",
                    s.min_delay_ms.to_string(),
                ),
                ("ARGYLL_DISPLAY_SETTLE_TIME_MULT", format!("{:.2}", s.mult)),
            ]
        })
        .unwrap_or_default()
    }

    /// The line-up box's side in pixels: true size from the EDID width when there is one.
    pub fn box_px(&self, screen_px: u32, screen_cm: u8) -> f64 {
        match px_per_mm(screen_px, screen_cm) {
            Some(k) => self.lineup.box_mm * k,
            None => self.lineup.fallback_width_share * f64::from(screen_px),
        }
    }

    /// The side of Argyll's square patch in pixels on a screen `screen_h` pixels tall, at scale `ss`.
    pub fn patch_px(&self, screen_h: u32, ss: f64) -> f64 {
        f64::from(screen_h) * self.keep_out.patch_share_at_scale1 * ss
    }

    /// The keep-out box's side in pixels around a patch of `patch_px`.
    pub fn keep_out_px(&self, patch_px: f64, screen_px: u32, screen_cm: u8) -> f64 {
        let k = &self.keep_out;
        let by_patch = patch_px * (1.0 + 2.0 * k.extra_each_side);
        let by_body =
            px_per_mm(screen_px, screen_cm).map_or(0.0, |p| (k.meter_body_mm + k.extra_mm) * p);
        by_patch.max(by_body)
    }

    /// Seconds a run is expected to take before it starts: a calibration from the data, a read from its patch count.
    pub fn expected_s(&self, calibrate: bool, patches: u32) -> f64 {
        if calibrate {
            self.timing.calibrate_minutes * 60.0
        } else {
            f64::from(patches) * self.timing.seconds_per_patch
        }
    }

    /// Seconds left with `fraction` done after `readings` readings in `elapsed_s`: the expected time at first, then
    /// the run's own pace.
    pub fn seconds_left(
        &self,
        fraction: f64,
        readings: u32,
        elapsed_s: f64,
        expected_s: f64,
    ) -> f64 {
        let f = fraction.clamp(0.0, 0.999);
        if readings >= self.timing.own_pace_after && f > 0.01 {
            elapsed_s * (1.0 - f) / f
        } else {
            (expected_s * (1.0 - f))
                .max(expected_s - elapsed_s)
                .max(0.0)
        }
    }

    /// Whether the meter sits on the box: the last readings agree and stand well above black.
    pub fn on_target(&self, box_reads: &[f64], black: f64) -> bool {
        let l = &self.lineup;
        let n = l.stable_reads;
        if n == 0 || box_reads.len() < n {
            return false;
        }
        let last = &box_reads[box_reads.len() - n..];
        let mean = last.iter().sum::<f64>() / n as f64;
        mean > black.max(1e-4) * l.on_ratio_min
            && last
                .iter()
                .all(|r| ((r - mean) / mean * 100.0).abs() <= l.stable_pct)
    }

    /// Whether the meter's centre (fractions of the screen) is near an edge and should be moved in once.
    pub fn near_edge(&self, at: (f64, f64)) -> bool {
        let [lo, hi] = self.lineup.centre_area;
        !(lo..=hi).contains(&at.0) || !(lo..=hi).contains(&at.1)
    }
}

impl Gates {
    /// The screen has warmed up: the last white readings agree.
    pub fn settled(&self, whites: &[f64]) -> bool {
        let n = self.white_reads;
        if n == 0 || whites.len() < n {
            return false;
        }
        let last = &whites[whites.len() - n..];
        let mean = last.iter().sum::<f64>() / n as f64;
        mean > 0.0
            && last
                .iter()
                .all(|w| ((w - mean) / mean * 100.0).abs() <= self.white_pct)
    }

    /// How far white moved during the run, in percent, when that is more than the run allows.
    pub fn moved(&self, start: f64, end: f64) -> Option<f64> {
        if start <= 0.0 {
            return None;
        }
        let pct = (end - start) / start * 100.0;
        (pct.abs() > self.end_white_pct).then_some(pct)
    }

    /// Light from other screens reaches this one: black is higher with them lit than dark, by both limits.
    pub fn stray(&self, black_dark: f64, black_lit: f64) -> bool {
        black_lit - black_dark > self.stray_nits
            && black_lit > black_dark.max(1e-5) * self.stray_ratio
    }
}

/// A part of the screen in fractions of its width and height: left, top, right, bottom.
pub type Area = [f64; 4];

/// Finding a meter that is not on the box: light one half of the area in grey (the rest black), read, keep the
/// brighter half, until the area is `stop_share` across. `read` draws the area and returns the meter's luminance.
/// Returns the centre, as fractions of the screen.
pub fn locate(stop_share: f64, mut read: impl FnMut(Area) -> Result<f64>) -> Result<(f64, f64)> {
    let mut a: Area = [0.0, 0.0, 1.0, 1.0];
    while (a[2] - a[0]).max(a[3] - a[1]) > stop_share {
        let (first, second) = if a[2] - a[0] >= a[3] - a[1] {
            let mid = (a[0] + a[2]) / 2.0;
            ([a[0], a[1], mid, a[3]], [mid, a[1], a[2], a[3]])
        } else {
            let mid = (a[1] + a[3]) / 2.0;
            ([a[0], a[1], a[2], mid], [a[0], mid, a[2], a[3]])
        };
        let (l1, l2) = (read(first)?, read(second)?);
        if l1.max(l2) <= 0.0 {
            bail!("The meter does not see this screen. Put it flat on the screen, then try again.");
        }
        a = if l1 >= l2 { first } else { second };
    }
    Ok(((a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0))
}

/// Argyll's measured update delay, from a line such as `Measured display update delay of 8 msec, using delay of 110
/// msec & 0 msec inst reaction`: (measured, used) in milliseconds.
pub fn update_delay(line: &str) -> Option<(u32, u32)> {
    let after = line.split("update delay of ").nth(1)?;
    let measured = after.split_whitespace().next()?.parse().ok()?;
    let used = after
        .split("using delay of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some((measured, used))
}

/// The meter lock: one process reads the colorimeter at a time, and never while another measuring program runs. The
/// lock is counted inside this process, so the kit's own steps can nest; the file is removed when the count drops to
/// nothing.
pub struct MeterLock(());

static HELD: Mutex<usize> = Mutex::new(0);

fn lock_path(cfg: &Config) -> PathBuf {
    paths::displays_dir().join(&cfg.lock.file)
}

pub const IN_USE: &str =
    "The meter is in use by another measurement. Wait for it to finish, then try again.";

impl MeterLock {
    pub fn take() -> Result<MeterLock> {
        let cfg = config()?;
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        if *held > 0 {
            *held += 1;
            return Ok(MeterLock(()));
        }
        let others = crate::sys::running(&cfg.lock.other_tools);
        if !others.is_empty() {
            bail!("{IN_USE} ({} is running)", others.join(", "));
        }
        let path = lock_path(cfg);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        for _ in 0..3 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    let _ = write!(f, "{}", std::process::id());
                    *held = 1;
                    return Ok(MeterLock(()));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let owner = fs::read_to_string(&path)
                        .ok()
                        .and_then(|s| s.trim().parse::<u32>().ok());
                    match owner {
                        // A lock left by a program that is gone (or by this one before a crash) is taken over.
                        Some(pid)
                            if pid == std::process::id() || !crate::sys::process_alive(pid) =>
                        {
                            let _ = fs::remove_file(&path);
                        }
                        // Unreadable: it may be being written this moment.
                        _ => bail!(IN_USE),
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!(IN_USE)
    }
}

impl Drop for MeterLock {
    fn drop(&mut self) {
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        *held = held.saturating_sub(1);
        if *held == 0
            && let Ok(cfg) = config()
        {
            let _ = fs::remove_file(lock_path(cfg));
        }
    }
}

/// Plain words for a tool's failure when its output shows the meter was busy.
pub fn friendly_error(lines: &[String]) -> Option<&'static str> {
    lines
        .iter()
        .any(|l| {
            let l = l.to_lowercase();
            l.contains("access failed") || l.contains("instrument is busy")
        })
        .then_some(IN_USE)
}
