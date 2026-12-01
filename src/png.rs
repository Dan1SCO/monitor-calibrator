//! A small PNG writer (stored zlib through flate2) so no image crate is needed. RGB for the pattern pack, RGBA for the
//! window's screenshots.

use anyhow::Result;
use flate2::{Compression, Crc, write::ZlibEncoder};
use std::{io::Write, path::Path};

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend(crc.sum().to_be_bytes());
}

/// Write 8 bit pixels (row by row) as a PNG with `channels` 3 (RGB) or 4 (RGBA).
pub fn write(path: &Path, width: u32, height: u32, channels: usize, pixels: &[u8]) -> Result<()> {
    anyhow::ensure!(channels == 3 || channels == 4, "a PNG here is RGB or RGBA");
    anyhow::ensure!(
        pixels.len() == width as usize * height as usize * channels,
        "the picture's size does not match its pixels"
    );
    let mut raw = Vec::with_capacity((width as usize * channels + 1) * height as usize);
    for row in pixels.chunks(width as usize * channels) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&raw)?;
    let idat = z.finish()?;
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::new();
    ihdr.extend(width.to_be_bytes());
    ihdr.extend(height.to_be_bytes());
    ihdr.extend([8, if channels == 3 { 2 } else { 6 }, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)?;
    Ok(())
}
