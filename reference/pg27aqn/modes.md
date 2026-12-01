# ASUS ROG Swift PG27AQN: picture modes and calibration plan

Read-only research. Nothing on the monitor, Windows or G-Assist was changed; the colorimeter was not used.
Sources: TFT = https://tftcentral.co.uk/reviews/asus-rog-swift-pg27aqn ; TT = https://www.techtoyreviews.com/asus-rog-swift-pg27aqn-review/ ;
MAN = ASUS manual https://dlcdnets.asus.com/pub/ASUS/LCD%20Monitors/PG27AQN/PG27AQN_English.pdf (section 3.1.2) ;
ROG = https://rog.asus.com/us/monitors/27-to-31-5-inches/rog-swift-360hz-pg27aqn-model/ (and /spec/) ;
G3D = https://www.guru3d.com/review/asus-pg27aqn-review-360hz-1440p-monitor/ ; DDC = ddc-read.log in this folder (live read of DISPLAY2).
"(inf)" marks my inference, not a source.

## 1. Panel

- AU Optronics "Ultra Fast IPS" M270DAN10.0, 8-bit native (FRC for 10/12-bit input), matte AG, 2560x1440, 360 Hz (TFT key specs and panel table).
- Backlight: TFT lists "KSF LED" (KSF = K2SiF6:Mn phosphor, narrow red). TT says PFS phosphor film (same class). Wide gamut, spectral class: white LED + red phosphor (inf: narrow red, green is still YAG/beta-SiAlON-like; no spectrum was published, so the colorimeter correction matters, see 5).
- Edge-lit, 24 vertical local-dimming zones (TFT HDR table; ASUS calls it "Variable Backlight"; other sites say 32, TFT measured 24). Flicker-free except in ULMB 2 mode (TFT).
- Gamut: quoted 98% DCI-P3 / 135% sRGB. TFT measured wide-gamut mode: 124.3% relative sRGB, 98.3% absolute sRGB, 94.4% DCI-P3; blue under-covers in every mode. AdobeRGB 91.8%.
- Contrast 875:1 to 895:1 measured (TFT), 800:1 after RGB calibration. Brightness range 63 to 530 cd/m2 (TFT); default 252 cd/m2.
- HDR: DisplayHDR 600, HDR10 only, 818 nits at 10% APL (TFT). Brightness slider becomes "Peak White (nits)" in HDR (MAN).
- Native NVIDIA G-SYNC module with Reflex Latency Analyzer, variable overdrive, ULMB 2 (needs G-SYNC off, TFT).
- DDC (live): caps say MCCS 2.2, vcp codes 10 12 14 16 18 1A 2E 52 59-5E 72 8A AC AE B6 C0 C8 C9 CA CC DC DF E2 E3 E6. Colour presets offered by 0x14: 03 04 05 06 07 08 09 0B 0C. No VCP code for GameVisual mode is exposed in the capabilities (0xDC reads 0; meaning unknown).

## 2. Factory state

- Default mode is Racing, Display Color Space sRGB, Variable Backlight Level 2, Dark Boost Off, OD Normal, gamma 2.2, 6500K, contrast 50, brightness 42 (TT).
- Factory report in the box: gamma 2.1 avg, 97.7% sRGB, 6500K, dE < 0.86 (TFT).
- As measured (TFT, sRGB space, VB off): white 6659K, greyscale avg 6792K, dE 2.1, gamma 2.04 on the "2.2" setting. Wide gamut: 6497K avg greyscale. TT also found 2.2 setting far from 2.2 (low gamma, raised blacks) and the blue channel drifting.
- Live DDC read of this unit (not changed): 0x14 = 5 (6500K preset, inf from MCCS: 05 = 6500K); RGB gains 0x16/0x18/0x1A = 100 / 100 / 100 of max 150; contrast 0x12 = 100 of 150; 0x72 = 30720 (0x7800, in the capability list as 78; inf: gamma 2.2); 0x10 brightness cur 250 max 450 (not an OSD 0-100 value; looks like nits, matches TFT default 252; do not assume a write mapping). Which GameVisual mode is active is not readable.

## 3. Modes (manual lists 7 GameVisual entries, ROG page lists 6)

ASUS manual modes: Scenery, Racing, Cinema, RTS/RPG, G-SYNC Esports, sRGB (MAN). ROG page adds FPS and omits Esports. Not found for this model: MOBA, Night Vision, ELMB / ELMB Sync (TT: no black frame insertion; ULMB 2 instead). Whether the OSD shows both FPS and Esports I could not confirm.

| Mode | Locked (MAN) | Adjustable | Notes |
|---|---|---|---|
| Racing (default) | Six-axis saturation | Brightness, contrast, colour temp (incl. User RGB), gamma, Dark Boost | TT: best base for calibration. Blue Light Filter 1-4 forces Racing defaults (MAN). |
| Scenery | Gamma, Dark Boost | Brightness, contrast, colour temp, saturation | Boosted contrast/colour; gamma cannot be set. |
| Cinema | Gamma, Dark Boost | same as Scenery | "Cools and saturates" (ROG). |
| RTS/RPG | not stated | presumably all | Raises saturation and sharpness contrast (ROG); locks not documented. |
| FPS | not stated | presumably all | Brightens shadows (ROG); locks not documented. |
| sRGB | Colour temp, brightness, contrast, gamma, six-axis | Not much | TT: brightness fixed near 125 nits, white worse than Racing + sRGB space. Not recommended. TFT calls the separate Display Color Space switch the real sRGB emulation. |
| G-SYNC Esports | not documented | not documented | TT: sets gamma 2.0, oversaturated, "nothing good". Likely what G-Assist's ESPORTS preset means (inf, unverified). |

Settings independent of mode: Display Color Space (sRGB or Wide Gamut, "active in every mode", TT; TFT: brightness, colour temp, RGB stay adjustable in sRGB space), Variable Backlight (OFF, 1-3), Blue Light Filter 0-4 (level 4 locks brightness, about 4500K), OD (OFF, Normal, Esports, Extreme), Aspect Control (incl. 25" mode), DP SDR YCbCr sRGB Gamma (ON = sRGB curve, OFF = BT.1886; applies to YCbCr signal only, MAN). Gamma steps: 1.8, 2.0, 2.2, 2.4, 2.6. Colour temp: 4000K, 5000K, 6500K, 7500K, 8200K, 9300K, 10000K, User (RGB gains 0-150 over DDC). Sharpness control: none listed in the manual.
HDR: when HDR is on, Blue Light Filter, YCbCr gamma and Auto SDR brightness are unavailable (MAN). No named HDR sub-modes are documented.

## 4. Response and motion (all sourced)

- OD Normal is the recommended setting at 360 Hz, 60 Hz and VRR (TFT, after NVIDIA's May 2023 ULMB 2 firmware: Normal has essentially no overshoot, 2.2 ms G2G, 80% refresh compliance; G-SYNC variable overdrive keeps VRR clean). Esports and Extreme add pale halos, no real speed gain (TFT, G3D, TweakTown). OFF only below about 100 FPS (G3D). Check the monitor firmware is the post-May-2023 one (inf: yours is newer).
- ELMB: not present. ULMB 2: only with G-SYNC off, max 270 nits at pulse width 100 (TFT), PW 10 gives 24 nits. Motion clarity as a theoretical 1440 Hz. A strobed picture is a different brightness and has to be calibrated separately; not suited to white D65 at 120 nits without lowering pulse width (inf).

## 5. What calibrating each mode means (recommendation)

Target for all: white D65 (x 0.3127 y 0.3290), 120 cd/m2, pitch-black room. Brightness at about 120 nits is roughly OSD brightness 15-17 (inf: TT got 100 nits at 12-13, default 42 = 252 nits); verify with the colorimeter, do not trust the number.

1. Racing (the one worth calibrating): Display Color Space = sRGB (or Wide Gamut plus an ICC/collink profile if you want full gamut for HDR/P3 work; TFT profiled in Wide Gamut). Variable Backlight Off, Dark Boost Off, Blue Light Filter 0, OD Normal. Colour temp User; start at gains 100/95/98 (TT) and iterate with the white-gain loop; gains cap at 150, default 100. Gamma setting 2.2 reads about 2.04 to 2.1, so also try the 2.4 step and pick the one nearest the target; the monitor has no fine gamma, so the residual goes in a calibration curve (LUT/ICC), as done for the MSI. Target gamma 2.2 for desktop and games; for a dark-room sRGB/cinema-like profile use 2.4 (BT.1886 via DP YCbCr gamma OFF applies only to YCbCr).
2. sRGB mode: nothing to calibrate (brightness, gains, gamma locked). Only worth a measurement; if its locked white lands near 6500K at about 125 nits it can serve as the fixed sRGB-preset. TT says white is worse than Racing.
3. Scenery / Cinema: gamma locked; calibrate white by gains and brightness only, then correct the curve with an ICC/LUT, or leave as colourful presets. Cinema is the natural "dark room 2.4" candidate but gamma cannot be set (inf: use LUT).
4. RTS/RPG, FPS: measure first (locks unknown); same white/brightness procedure. These raise saturation and shadow levels by design.
5. Esports: gamma 2.0, skip (TT).
6. HDR: not calibrated by gains; leave at ASUS defaults.
Saved modes on Windows: since the PG27AQN gains are per-mode in the OSD, ask: do the DDC colour codes (0x16/18/1A, 0x14) persist per GameVisual mode? Not determined; test by reading codes before and after the OSD mode change (reads only).

## 6. Not determined

- RTINGS page text was empty through the fetcher; Tom's Hardware, Hardware Unboxed / Monitors Unboxed, PCMonitors and Blur Busters pages were not read. Only TFT, TT, G3D, TweakTown snippets, ASUS manual and ROG pages.
- Per-mode measured white/gamma for Scenery, Cinema, RTS/RPG, FPS (only Racing, sRGB, Esports, BLF-4 measured, by TT).
- Whether FPS and Esports both exist on current firmware; locks for RTS/RPG and FPS; the DDC mode code; what gassist DEFAULT/ESPORTS map to (gassist_query_feature_status monitor_preset returned "not available").
- Actual spectrum of the backlight (needed to choose the colorimeter correction; an i1Display3 needs a CCSS for a KSF/PFS wide gamut LCD, or a spectrophotometer-made matrix; none was found for this model).
- Current mode and OSD settings of this unit (only DDC codes were read).
