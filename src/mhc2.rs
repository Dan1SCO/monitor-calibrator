//! The Windows HDR profile: an ICC version 4 display profile with Microsoft's `MHC2` tag, which carries the screen's
//! minimum and peak luminance (ST 2086) beside its primaries, white point and full-frame luminance in the ordinary tags.
//! Layout from Microsoft's "Windows hardware display color calibration pipeline" page and checked against the MHC2
//! profiles already on this PC (the same tag order, the identity matrix and two-entry identity curves).
//!
//! This kit writes only the metadata case Microsoft documents for HDR calibration: the matrix and the three curves are
//! the identity. It does not change the picture; it tells Windows what the screen can really do, so games and the HDR
//! apps see the true peak. It never touches the SDR profile.

use crate::hdr::{Analysis, ProfileCfg};
use anyhow::{Context, Result, bail};

const D50: [f64; 3] = [0.9642, 1.0, 0.8249];
const BRADFORD: [[f64; 3]; 3] = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];

fn mul3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    let mut o = [0.0; 3];
    for (r, row) in m.iter().enumerate() {
        o[r] = row[0] * v[0] + row[1] * v[1] + row[2] * v[2];
    }
    o
}

fn inv3(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let d = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let c = |a: usize, b: usize, c: usize, e: usize| m[a][b] * m[c][e];
    [
        [
            (c(1, 1, 2, 2) - c(1, 2, 2, 1)) / d,
            (c(0, 2, 2, 1) - c(0, 1, 2, 2)) / d,
            (c(0, 1, 1, 2) - c(0, 2, 1, 1)) / d,
        ],
        [
            (c(1, 2, 2, 0) - c(1, 0, 2, 2)) / d,
            (c(0, 0, 2, 2) - c(0, 2, 2, 0)) / d,
            (c(0, 2, 1, 0) - c(0, 0, 1, 2)) / d,
        ],
        [
            (c(1, 0, 2, 1) - c(1, 1, 2, 0)) / d,
            (c(0, 1, 2, 0) - c(0, 0, 2, 1)) / d,
            (c(0, 0, 1, 1) - c(0, 1, 1, 0)) / d,
        ],
    ]
}

fn matmul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}

/// The Bradford matrix that moves colours from a white of `from` (XYZ, Y = 1) to D50: the profile's `chad`.
fn chad(from: [f64; 3]) -> [[f64; 3]; 3] {
    let (s, d) = (mul3(&BRADFORD, from), mul3(&BRADFORD, D50));
    let scale = [
        [d[0] / s[0], 0.0, 0.0],
        [0.0, d[1] / s[1], 0.0],
        [0.0, 0.0, d[2] / s[2]],
    ];
    matmul(&inv3(&BRADFORD), &matmul(&scale, &BRADFORD))
}

fn xyz_of_xy(xy: [f64; 2]) -> [f64; 3] {
    [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]]
}

fn s15(v: f64) -> [u8; 4] {
    ((v * 65536.0).round() as i32).to_be_bytes()
}

fn xyz_tag(v: [f64; 3]) -> Vec<u8> {
    let mut t = b"XYZ \0\0\0\0".to_vec();
    for x in v {
        t.extend(s15(x));
    }
    t
}

fn mluc(text: &str) -> Vec<u8> {
    let u: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut t = b"mluc\0\0\0\0".to_vec();
    t.extend(1u32.to_be_bytes());
    t.extend(12u32.to_be_bytes());
    t.extend(b"enUS");
    t.extend((u.len() as u32).to_be_bytes());
    t.extend(28u32.to_be_bytes());
    t.extend(u);
    t
}

/// What goes into the profile.
#[derive(Debug, Clone)]
pub struct Numbers {
    pub white_xy: [f64; 2],
    pub primaries_xy: [[f64; 2]; 3],
    pub min_nits: f64,
    pub peak_nits: f64,
    pub full_frame_nits: f64,
}

impl Numbers {
    /// From an analysis; None when the readings lack the white or the primaries, or were taken through a profile that
    /// changes colours.
    pub fn from_analysis(a: &Analysis, cfg: &ProfileCfg) -> Option<Numbers> {
        // Readings taken through a correcting HDR profile describe the screen with that correction on: they are not
        // the screen's own primaries and white.
        if a.through.is_some() {
            return None;
        }
        Some(Numbers {
            white_xy: a.white_xy?,
            primaries_xy: a.primaries_xy?,
            min_nits: a.black_nits.unwrap_or(cfg.min_nits_when_unreadable),
            peak_nits: a.peak_nits,
            full_frame_nits: a.full_frame_nits,
        })
    }
}

/// Build the profile. `title` is its description (the name people see in Windows' colour settings).
pub fn build(
    n: &Numbers,
    title: &str,
    copyright: &str,
    date: chrono::DateTime<chrono::Utc>,
) -> Result<Vec<u8>> {
    if n.peak_nits <= n.min_nits || n.peak_nits > 10_000.0 {
        bail!(
            "the peak {:.1} and black {:.4} cd/m2 do not make a range",
            n.peak_nits,
            n.min_nits
        );
    }
    let white = xyz_of_xy(n.white_xy);
    // The primaries, with their white of Y = 1, then moved to D50 as the standard asks of profile colorants.
    let p: Vec<[f64; 3]> = n.primaries_xy.iter().map(|&xy| xyz_of_xy(xy)).collect();
    let cols = [
        [p[0][0], p[1][0], p[2][0]],
        [p[0][1], p[1][1], p[2][1]],
        [p[0][2], p[1][2], p[2][2]],
    ];
    let s = mul3(&inv3(&cols), white);
    let adapt = chad(white);
    let colorant = |i: usize| mul3(&adapt, [p[i][0] * s[i], p[i][1] * s[i], p[i][2] * s[i]]);

    let mut chad_t = b"sf32\0\0\0\0".to_vec();
    for row in adapt {
        for v in row {
            chad_t.extend(s15(v));
        }
    }
    let l = n.full_frame_nits;
    // The MHC2 tag: header, identity 3x4 matrix, three identity curves of two entries (0 and 1).
    let mut m = b"MHC2\0\0\0\0".to_vec();
    m.extend(2u32.to_be_bytes());
    m.extend(s15(n.min_nits));
    m.extend(s15(n.peak_nits));
    for off in [36u32, 84, 100, 116] {
        m.extend(off.to_be_bytes());
    }
    for v in [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        m.extend(s15(v));
    }
    for _ in 0..3 {
        m.extend(b"sf32\0\0\0\0");
        m.extend(s15(0.0));
        m.extend(s15(1.0));
    }
    // An identity transfer curve: 'curv' with no entries.
    let curv = b"curv\0\0\0\0\0\0\0\0".to_vec();

    let mut tags: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cprt", mluc(copyright)),
        (b"rTRC", curv.clone()),
        (b"gTRC", curv.clone()),
        (b"bTRC", curv),
        (b"chad", chad_t),
        (b"rXYZ", xyz_tag(colorant(0))),
        (b"gXYZ", xyz_tag(colorant(1))),
        (b"bXYZ", xyz_tag(colorant(2))),
        (b"wtpt", xyz_tag(D50)),
        (b"lumi", xyz_tag([l, l, l])),
        (b"MHC2", m),
        (b"desc", mluc(title)),
    ];
    let table_len = 4 + 12 * tags.len();
    let mut body: Vec<u8> = Vec::new();
    let mut table: Vec<u8> = (tags.len() as u32).to_be_bytes().to_vec();
    // The three curves share one block, as the Windows profiles do.
    let mut shared_curv: Option<u32> = None;
    for (sig, data) in tags.drain(..) {
        let off = if sig[1..] == *b"TRC" {
            match shared_curv {
                Some(o) => o,
                None => {
                    let o = (128 + table_len + body.len()) as u32;
                    body.extend(&data);
                    shared_curv = Some(o);
                    o
                }
            }
        } else {
            let o = (128 + table_len + body.len()) as u32;
            body.extend(&data);
            o
        };
        table.extend(sig.as_slice());
        table.extend(off.to_be_bytes());
        table.extend((data.len() as u32).to_be_bytes());
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
    }
    let mut h = vec![0u8; 128];
    let size = (128 + table.len() + body.len()) as u32;
    h[0..4].copy_from_slice(&size.to_be_bytes());
    h[4..8].copy_from_slice(b"mcal");
    h[8..12].copy_from_slice(&0x0440_0000u32.to_be_bytes());
    h[12..16].copy_from_slice(b"mntr");
    h[16..20].copy_from_slice(b"RGB ");
    h[20..24].copy_from_slice(b"XYZ ");
    use chrono::{Datelike, Timelike};
    for (i, v) in [
        date.year() as u16,
        date.month() as u16,
        date.day() as u16,
        date.hour() as u16,
        date.minute() as u16,
        date.second() as u16,
    ]
    .iter()
    .enumerate()
    {
        h[24 + 2 * i..26 + 2 * i].copy_from_slice(&v.to_be_bytes());
    }
    h[36..40].copy_from_slice(b"acsp");
    h[40..44].copy_from_slice(b"MSFT");
    // Attributes as the Windows profiles have them (transparency), relative colorimetric intent.
    h[63] = 1;
    h[67] = 1;
    for (i, v) in D50.iter().enumerate() {
        h[68 + 4 * i..72 + 4 * i].copy_from_slice(&s15(*v));
    }
    h[80..84].copy_from_slice(b"mcal");
    let mut out = h;
    out.extend(table);
    out.extend(body);
    Ok(out)
}

/// What a profile file says (read back from the bytes, not from what was meant to be written).
#[derive(Debug, Clone)]
pub struct Info {
    pub min_nits: f64,
    pub peak_nits: f64,
    pub full_frame_nits: f64,
    pub curve_entries: u32,
    pub matrix_is_identity: bool,
    /// All three curves are straight lines from 0 to 1 (or absent).
    pub luts_identity: bool,
    pub tags: Vec<String>,
}

impl Info {
    /// The profile changes no colour on the screen: an identity matrix and identity curves (metadata only).
    pub fn is_identity(&self) -> bool {
        self.matrix_is_identity && self.luts_identity
    }
}

pub fn read_info(b: &[u8]) -> Result<Info> {
    if b.len() < 132 || &b[36..40] != b"acsp" {
        bail!("not an ICC profile");
    }
    let rd = |o: usize| -> Result<u32> {
        Ok(u32::from_be_bytes(
            b.get(o..o + 4).context("short file")?.try_into()?,
        ))
    };
    let fx = |o: usize| -> Result<f64> { Ok(rd(o)? as i32 as f64 / 65536.0) };
    let count = rd(128)? as usize;
    let mut tags = Vec::new();
    let (mut mhc, mut lumi) = (None, None);
    for i in 0..count {
        let e = 132 + 12 * i;
        let sig = String::from_utf8_lossy(b.get(e..e + 4).context("short file")?).into_owned();
        let off = rd(e + 4)? as usize;
        match sig.as_str() {
            "MHC2" => mhc = Some(off),
            "lumi" => lumi = Some(off),
            _ => {}
        }
        tags.push(sig);
    }
    let o = mhc.context("no MHC2 tag")?;
    if b.get(o..o + 4) != Some(b"MHC2".as_slice()) {
        bail!("the MHC2 tag is not an MHC2 tag");
    }
    let matrix_off = rd(o + 20)? as usize;
    let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let matrix_is_identity = matrix_off == 0
        || (0..12)
            .all(|k| fx(o + matrix_off + 4 * k).is_ok_and(|v| (v - identity[k]).abs() < 1e-4));
    let entries = rd(o + 8)? as usize;
    let luts_identity = entries == 0
        || [24usize, 28, 32].iter().all(|&field| {
            let Ok(off) = rd(o + field) else { return false };
            off == 0
                || (0..entries).all(|i| {
                    let want = if entries > 1 {
                        i as f64 / (entries - 1) as f64
                    } else {
                        0.0
                    };
                    fx(o + off as usize + 8 + 4 * i).is_ok_and(|v| (v - want).abs() < 1e-3)
                })
        });
    Ok(Info {
        luts_identity,
        min_nits: fx(o + 12)?,
        peak_nits: fx(o + 16)?,
        full_frame_nits: match lumi {
            Some(l) => fx(l + 12)?,
            None => bail!("no lumi tag"),
        },
        curve_entries: rd(o + 8)?,
        matrix_is_identity,
        tags,
    })
}

/// Ask Windows itself whether it takes the file as a colour profile with an MHC2 tag. Reads the file only: nothing is
/// installed and no association is made.
#[cfg(windows)]
pub fn windows_accepts(path: &std::path::Path) -> Result<(bool, bool)> {
    use windows::{
        Win32::UI::ColorSystem::{
            CloseColorProfile, IsColorProfileTagPresent, IsColorProfileValid, OpenColorProfileW,
            PROFILE, PROFILE_FILENAME, PROFILE_READ,
        },
        core::BOOL,
    };
    let mut wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let prof = PROFILE {
        dwType: PROFILE_FILENAME,
        pProfileData: wide.as_mut_ptr().cast(),
        cbDataSize: (wide.len() * 2) as u32,
    };
    // SAFETY: `prof` points at a NUL-terminated wide path that outlives the calls; the handle is closed once.
    unsafe {
        // FILE_SHARE_READ = 1, OPEN_EXISTING = 3.
        let h = OpenColorProfileW(&prof, PROFILE_READ, 1, 3);
        if h == 0 {
            bail!("Windows would not open the profile file");
        }
        let mut valid = BOOL(0);
        let ok_valid = IsColorProfileValid(h, &mut valid).as_bool() && valid.as_bool();
        let mut present = BOOL(0);
        let ok_tag = IsColorProfileTagPresent(h, u32::from_be_bytes(*b"MHC2"), &mut present)
            .as_bool()
            && present.as_bool();
        let _ = CloseColorProfile(Some(h));
        Ok((ok_valid, ok_tag))
    }
}
