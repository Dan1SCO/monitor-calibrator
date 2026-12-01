# PG27AQN (DISPLAY2) colorimeter correction and calibration route

Date 2026-11-30. READ-ONLY research. Nothing written to the monitor or Windows, no gassist set tool, colorimeter not used.
Files: `ccss/` (downloaded corrections), `api_all.json` (whole DisplayCAL database, 5607 entries, 34 MB), `pfs_list.tsv`
(705 phosphor/QD entries), `doc_*.txt` (Argyll 3.5.0 docs as text), `ddc-read.ps1` + `ddc-read-output.txt` (read-only DDC).
Another session also wrote `control.md` and `modes.md` here; I left them alone.

## Answer first
- An exact, spectrometer-measured CCSS for this very monitor EXISTS in the DisplayCAL database, two of them, both measured
  with an i1 Pro 2 (spectrometer) in Dec 2022:
  - `ccss/ASUSTek_COMPUTER_INC_ROG_PG27AQN_WG__i1_Pro_2__58f0de51.ccss` (wide gamut mode)
  - `ccss/ASUSTek_COMPUTER_INC_ROG_PG27AQN_sRGBmode__i1_Pro_2__a4b79ca9.ccss` (OSD sRGB colour space)
- Use the WG one for the native-gamut mode and the sRGBmode one when the OSD "Display color space" is sRGB.
- The i1 Display Pro has no usable built-in correction for this backlight: Argyll offers only generic non-refresh / refresh
  (`-y n|l`, `-y r|c`), so a CCSS is mandatory for white-LED+KSF (PFS phosphor) wide gamut.
- Argyll's bundled `ref` folder has only `CRT.ccss` (plus `oled.cmf`, `oled_pos.cmf` observers): nothing for this panel.
- Panel siblings are not needed because the exact model exists. Backup siblings are listed below.

## 1. The CCSS files (how I got them)
API call: `https://colorimetercorrections.displaycal.net/?get=1&type=ccss&json=1&manufacturer=*&display=*` (returns the
whole database; `display=PG27` alone returned `[]`, so the search is exact-match; I filtered locally with jq on DESCRIPTOR).
Raw CGATS text is the `cgats` field of each JSON entry; I wrote it to `.ccss` unchanged.

| field | WG file | sRGBmode file |
|---|---|---|
| DESCRIPTOR | ASUSTek COMPUTER INC ROG PG27AQN WG (i1 Pro 2) | ASUSTek COMPUTER INC ROG PG27AQN sRGBmode (i1 Pro 2) |
| hash (API) | 58f0de51ca7c1bf9663b244535a1e649 | a4b79ca9d24feb09f84a4003eda3ffa3 |
| ORIGINATOR | Argyll ccxxmake | Argyll ccxxmake |
| CREATED / uploaded | 2022-12-15 00:11 / 2022-12-14 22:12 | 2022-12-15 00:13 / 2022-12-14 22:13 |
| REFERENCE | X-Rite i1 Pro 2 (spectrometer) | same |
| TECHNOLOGY | "Unknown" (not set; it is KSF/PFS-phosphor LED IPS) | "Unknown" |
| DISPLAY_TYPE_REFRESH | YES | YES |
| bands | 109, 370-730 nm (norm 1.0), 4 sets: white, red, green, blue | same |

Checks I ran on the data:
- Peaks (white set peaks at 633 nm = KSF red; green 536 nm; blue 460 nm). Blue 460 nm matches TFTCentral's measured 462 nm
  blue peak for this panel (https://tftcentral.co.uk/reviews/asus-rog-swift-pg27aqn), so the file is for the right backlight.
- The two files differ as expected: white set differs 0.5 %, red 24 %, green 20 %, blue 10 % (sum of absolute differences /
  sum), because the OSD sRGB space mixes the primaries. Using the wrong one would put the primaries wrong; white (what dispcal
  mostly tunes) is nearly the same.
- TECHNOLOGY "Unknown" and `DISPLAY_TYPE_REFRESH "YES"` are how the uploader saved them. Argyll treats the CCSS spectra as the
  truth; the flag only affects instrument mode choice. I did not test either file on the instrument (colorimeter busy). UNKNOWN:
  how accurate the correction is for this unit; one i1 Pro 2 measurement of one sample. Fix: after calibrating, check white
  against the MSI-calibrated white with the same meter, or measure once with a spectrometer if one is ever available.

Backup siblings (same KSF/PFS-phosphor white LED type), saved in `ccss/`, all i1 Pro 2, all TECHNOLOGY "LCD PFS Phosphor IPS" unless noted:
`ASUSTek ROG XG27AQ` (d7de6e5a, blue peak 446 nm, 633/540 nm), `ASUSTek PA27UCGE` (3c9ab96b and 3 others, 630/533/456 nm),
`Samsung Odyssey S32DG700` (3b6ecd94, 630/536/450 nm), `ROG XG27AQNGV` (bb72627d, TECHNOLOGY Unknown, 636/540/453 nm), ASUS
`ROG XG27AQM` WG and sRGBmode, and several LG UltraGear. The 460 nm blue and 633 nm red of the exact PG27AQN files fit best;
use a sibling only if the exact one gives a visibly wrong white.

AUO sibling check: TFTCentral gives the panel as AU Optronics M270DAN10.0, KSF LED, "Ultra Fast IPS". I did not find a database
entry labelled with that panel code, and I could not confirm that Alienware AW2723DF (LG Nano IPS) or Acer XB273U F share the
panel (they likely do not); I did not use them.

## 2. Panel facts that shape the plan (sources)
- Native gamut about DCI-P3 94 % / sRGB 124 % relative; blue under-covers in every mode (TFTCentral).
- OSD has a "Display color space" switch sRGB / wide gamut, separate from the picture modes; default is sRGB. sRGB colour space
  covers only 92.6 % absolute sRGB (blue clamp too aggressive), WG mode covers 98.3 % of sRGB (TFTCentral). Colour temp and RGB
  gain stay available in both.
- Default gamma is low: 2.04 average at the "2.2" setting; white 6659 K; contrast 875:1 (TFTCentral). Another review found the
  separate "sRGB" picture mode locks brightness and is worse than Racing mode + sRGB colour space
  (https://www.techtoyreviews.com/asus-rog-swift-pg27aqn-review/).
- 8-bit panel with FRC in the G-SYNC module for 10/12-bit input (TFTCentral).
- Read-only DDC on DISPLAY2 (`ddc-read-output.txt`): MCCS 2.2, VCP 0x10 brightness 250/450, 0x12 contrast 100/150, 0x14 preset 5
  (6500K), 0x16/0x18/0x1A gains 100/150. Which OSD mode is active is not readable. gassist `monitor_preset` = "not available",
  G-SYNC on for both monitors. Details in `control.md`.

## 3. ArgyllCMS commands (v3.5.0, i1d3 = display index 2)
`dispcal -d2` is DISPLAY2 here (`dispcal` lists `2 = 'DISPLAY2, at 2560, 0, 2560x1440'`). Warm up 30+ min. Disable HDR and
"Automatically manage color for apps" for DISPLAY2 while measuring (reported to break detection/saving on 24H2+, see
https://lightillusion.com/windows_colour_management.html). Keep ULMB 2, variable backlight (local dimming) and the ambient
light sensor OFF (TFTCentral disabled them to measure). Doc flags: `doc_dispcal.txt`.

Native gamut (OSD colour space = wide gamut), D65, 120 cd/m2, gamma 2.2, no clamp, high quality:
```
dispcal -v -d2 -yn -X "ccss\ASUSTek_COMPUTER_INC_ROG_PG27AQN_WG__i1_Pro_2__58f0de51.ccss" -t6500 -b120 -g2.2 -qh -o -O "PG27AQN WG D65 120 g2.2" pg27aqn-wg
```
- Interactive first pass adjusts the monitor: set colour preset to User (0x14=0x0B) and trim R/G/B gain (OSD or VCP
  0x16/0x18/0x1A) to near D65, brightness (0x10) to 120; then dispcal's table fine-tunes the rest in the video LUT.
  `-m` skips the interactive monitor-control step if gains are already set. The `-yn` is the i1d3 non-refresh base mode; with `-X` the CCSS
  supplies the correction. `-t6500` is the daylight locus (D65), `-b120` white target, `-g2.2` pure power law
  (use `-G2.2` for "technical" gamma incl. offset; default `-f` makes the whole black offset output offset).
- Black point: IPS contrast about 875:1, so black will not be near zero; dispcal's default blends toward the target hue (`-k`).
  Do not use `-B` or a forced black.
- Then profile: `dispread -d2 -yn -X ... -k pg27aqn-wg.cal pg27aqn-wg` and `colprof -v -qh -al -S sRGB.icm pg27aqn-wg`
  (or `-o` above for a quick matrix profile). Install with `dispwin -d2 -I pg27aqn-wg.icm`.
  Verify after with `dispcal -d2 -yn -X <same ccss> -z` (verify only, installed curves), or add `-e` to the calibration run.

Clamped sRGB colour space (the OSD sRGB space exists), gamma 2.4 target like the MSI's sRGB preset (BT.1886 on the MSI):
```
dispcal -v -d2 -yn -X "ccss\ASUSTek_COMPUTER_INC_ROG_PG27AQN_sRGBmode__i1_Pro_2__a4b79ca9.ccss" -t6500 -b120 -G2.4 -f0 -qh -o -O "PG27AQN sRGB D65 120 g2.4" pg27aqn-srgb
```
(`-f0` = no black offset, i.e. a pure power gamma 2.4 curve; for a BT.1886-like shape with a lifted black use the default `-f`
with `-g2.4`.) Caveat: this space loses blue (92.6 % sRGB), so I would not choose it for accuracy; see section 5.

## 4. Does a VCGT on DISPLAY2 coexist with the MSI's on DISPLAY1?
Yes in principle: the Windows gamma ramp / vcgt is per output. Argyll `dispwin -d N -I profile.icm` installs the profile for display N
and loads its vcgt for that display only; `dispwin -d N -L` reloads per display (`doc_dispwin.txt`, "-L: fetches the current
installed system profile for the chosen display"). Windows' own calibration loader (Task Scheduler "Calibration Loader") also
applies each display's default profile. Cautions:
- ACM interferes: with "Automatically manage color for apps" on, reports say profiling tools detect the wide gamut wrongly or fail
  saving (lightillusion link above); and under ACM with a valid MHC2 profile `vcgt` is ignored (dantmnf/MHC2 README,
  https://github.com/dantmnf/MHC2). So decide the route per display; DISPLAY1 stays on vcgt.
- Multi-monitor profile mix-ups are reported with ACM profiles when a monitor is disabled/unplugged
  (https://github.com/dantmnf/MHC2/issues/10).
- NOT verified here: whether NVIDIA applies the ramp with dithering on this 8-bit-plus-FRC G-SYNC-module path, and whether the
  G-SYNC module/ULMB 2 changes the ramp. Check by loading the cal and reading banding on a gray ramp.

## 5. ACM with an MHC2 profile vs VCGT for the native-gamut mode
Microsoft: MHC2 is a private ICC tag that programs the display pipeline (matrix + regamma LUT); with Advanced Color, Windows does
system colour management and SDR apps get sRGB (https://learn.microsoft.com/en-us/windows/win32/wcs/display-calibration-mhc ,
https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range ,
https://learn.microsoft.com/en-us/windows/win32/wcs/advanced-color-icc-profiles). SDR ACM needs a valid MHC ICC profile;
as of 24H2 only `lumi`, `MHC2` and primaries are used, and ACM assumes an sRGB tone curve unless the MHC2 LUT recalibrates the
transfer (`MHC2Gen sdr-acm --calibrate-transfer`, dantmnf/MHC2).
Assessment for this monitor:
- ACM wins for the wide-gamut mode: it maps ALL SDR content to sRGB using the measured native primaries, so no app needs a
  profile, and you keep the full 98.3 % sRGB coverage that the OSD sRGB space throws away (92.6 %). VCGT alone only fixes greyscale
  and gamma; wide-gamut colour would stay oversaturated for non-colour-managed apps/games.
- VCGT wins for simplicity, for the clamped OSD sRGB space (no gamut mapping needed), and for the MSI path which already works.
- Recommended route (no trial of both): native gamut + ACM/MHC2 built from the Argyll measurement
  (dispcal -> `dispread` -> `colprof` profile with measured primaries, then `MHC2Gen sdr-acm --calibrate-transfer`, or Gloam
  https://github.com/halideworks/gloam which drives ArgyllCMS with the same `.ccss` and installs MHC2). Gamma target would be the
  sRGB curve for ACM, not 2.2/2.4.
- UNKNOWN / not verified: whether Windows 11 build 26300 ACM is currently enabled for DISPLAY2 (I did not read or change it),
  how ACM interacts with G-SYNC/Reflex, borderless-fullscreen games or HDR toggles, and whether ACM "qualifies" this display
  without a manufacturer-provisioned profile (a valid user MHC profile is the override per Microsoft doc). Needs a hands-on check.
- If you want the game gamma to stay 2.2 as on the MSI, use the VCGT route in WG mode instead.

## 6. What I could not determine
- Any measured accuracy of the CCSS on this unit (colorimeter busy, instructed not to use).
- Active OSD mode, active "Display color space", gamma setting (not readable through DDC; VCP 0x14 only returns the temperature preset).
- Panel codes of Alienware AW2723DF / Acer XB273U F siblings and whether the DB holds their spectra (none labelled for them).
- Whether a write to VCP 0x14/0x16/0x18/0x1A is accepted and stored per mode (forbidden to test).
