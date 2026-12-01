//! A screenshot of the window as a PNG, for checking a screen at a given size without clicking through.

use anyhow::Result;
use std::path::Path;

/// Write RGBA pixels (row by row) as a PNG.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    crate::png::write(path, width, height, 4, rgba)
}
