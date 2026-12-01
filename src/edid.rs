//! EDID parsing: the facts a monitor reports about itself (read-only).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Edid {
    /// Three-letter manufacturer id, for example "MSI".
    pub vendor: String,
    pub product: u16,
    pub serial_number: u32,
    /// Text serial from a descriptor, when the monitor has one.
    pub serial_text: Option<String>,
    /// Model name from the name descriptor.
    pub name: Option<String>,
    pub week: u8,
    pub year: u16,
    pub width_cm: u8,
    pub height_cm: u8,
    /// Red, green, blue and white point as CIE xy.
    pub primaries: [[f64; 2]; 3],
    pub white_xy: [f64; 2],
    /// Digital input (true) or analogue.
    pub digital: bool,
}

impl Edid {
    /// Parse the 128-byte base block (more bytes are ignored). None when it is not an EDID.
    pub fn parse(b: &[u8]) -> Option<Edid> {
        const HEADER: [u8; 8] = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0];
        if b.len() < 128 || b[..8] != HEADER {
            return None;
        }
        let m = u16::from_be_bytes([b[8], b[9]]);
        let letter = |v: u16| char::from(b'A' + (v & 0x1F).saturating_sub(1) as u8);
        let vendor: String = [letter(m >> 10), letter(m >> 5), letter(m)]
            .iter()
            .collect();
        let mut name = None;
        let mut serial_text = None;
        for d in (0..4).map(|i| &b[54 + 18 * i..72 + 18 * i]) {
            if d[0] == 0 && d[1] == 0 {
                let text = || {
                    let s: String = d[5..18]
                        .iter()
                        .take_while(|&&c| c != 0x0A)
                        .map(|&c| char::from(c))
                        .collect();
                    s.trim().to_string()
                };
                match d[3] {
                    0xFC => name = Some(text()),
                    0xFF => serial_text = Some(text()),
                    _ => {}
                }
            }
        }
        // Chromaticity: 10-bit values, low two bits in bytes 25 and 26.
        let lo = |byte: u8, shift: u8| u16::from((byte >> shift) & 3);
        let val = |hi: u8, low: u16| (f64::from(u16::from(hi) << 2 | low)) / 1024.0;
        let (c1, c2) = (b[25], b[26]);
        let primaries = [
            [val(b[27], lo(c1, 6)), val(b[28], lo(c1, 4))],
            [val(b[29], lo(c1, 2)), val(b[30], lo(c1, 0))],
            [val(b[31], lo(c2, 6)), val(b[32], lo(c2, 4))],
        ];
        let white_xy = [val(b[33], lo(c2, 2)), val(b[34], lo(c2, 0))];
        Some(Edid {
            vendor,
            product: u16::from_le_bytes([b[10], b[11]]),
            serial_number: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            serial_text,
            name,
            week: b[16],
            year: 1990 + u16::from(b[17]),
            width_cm: b[21],
            height_cm: b[22],
            primaries,
            white_xy,
            digital: b[20] & 0x80 != 0,
        })
    }

    /// What can be told of a monitor without its EDID bytes (macOS on Apple Silicon does not list them): the
    /// manufacturer code packed as in an EDID (as CoreGraphics gives it), the product code and the serial number.
    pub fn from_ids(pnp: u32, product: u32, serial: u32, name: Option<String>) -> Edid {
        let letter = |v: u32| char::from(b'A' + ((v & 0x1F).saturating_sub(1)) as u8);
        Edid {
            vendor: [letter(pnp >> 10), letter(pnp >> 5), letter(pnp)]
                .iter()
                .collect(),
            product: product as u16,
            serial_number: serial,
            name,
            digital: true,
            ..Edid::default()
        }
    }

    /// Stable id for result folders: vendor, product, serial, for example "MSI-3CB0-00000001".
    pub fn monitor_id(&self) -> String {
        let serial = self
            .serial_text
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{:08X}", self.serial_number));
        format!("{}-{:04X}-{}", self.vendor, self.product, serial)
    }
}

/// Parse hex text as `ioreg` prints it (for example `<00ffffff...>`) into bytes.
pub fn bytes_from_hex(s: &str) -> Vec<u8> {
    let digits: Vec<u8> = s.bytes().filter(u8::is_ascii_hexdigit).collect();
    let (pairs, _) = digits.as_chunks::<2>();
    pairs
        .iter()
        .filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect()
}
