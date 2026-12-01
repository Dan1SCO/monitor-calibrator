//! macOS DDC/CI. Not built yet: Intel needs IOI2C and Apple Silicon the private IOAVService calls (stage 2).
//! Until then the program falls back to guided on-screen-menu steps, so DDC is never required.

use super::{Port, Vcp};
use crate::display::Display;
use anyhow::{Result, bail};

pub struct MacPort;

impl MacPort {
    pub fn open(display: &Display) -> Result<MacPort> {
        if display.built_in {
            bail!("a built-in screen has no DDC; set its brightness with the brightness keys");
        }
        bail!(
            "changing monitor settings from the program is not available on a Mac yet; the program will guide you through the monitor's own menu"
        )
    }
}

impl Port for MacPort {
    fn read(&mut self, _: u8) -> Result<Vcp> {
        bail!("DDC is not available on a Mac yet")
    }
    fn capabilities(&mut self) -> Result<String> {
        bail!("DDC is not available on a Mac yet")
    }
    fn set(&mut self, _: u8, _: u32) -> Result<()> {
        bail!("DDC is not available on a Mac yet")
    }
}
