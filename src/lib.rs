//! Portable monitor calibration kit: one Rust codebase for Windows and macOS.

pub mod analyse;
pub mod app;
pub mod argyll;
#[cfg(target_os = "macos")]
pub mod colorsync;
pub mod data;
pub mod ddc;
pub mod display;
pub mod edid;
pub mod flow;
pub mod jobs;
pub mod loader;
pub mod matching;
pub mod paths;
pub mod prechecks;
pub mod prepare;
pub mod profile;
pub mod progress;
pub mod report;
pub mod results;
pub mod solve;
pub mod sys;
pub mod ti3;
pub mod undo;
