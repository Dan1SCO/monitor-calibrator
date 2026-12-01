# ROG Swift PG27AQN (DISPLAY2) calibration plan

Date 2026-11-30. Written under a read-only brief: nothing on the monitor, Windows or G-Assist was changed, no gassist set tool
was called, the colorimeter was not used. Only DDC reads (`ddc-snapshot.ps1`, new, read-only) were run.
Inputs checked: `modes.md`, `control.md`, `correction.md`, `ddc-read.log`, `ddc-read.ps1`, `doc_instruments.txt`, and the MSI scripts
(`..\ddc.ps1`, `..\calibration\cal-lib.ps1`, `calibrate-round.ps1`, `measure.ps1`).
Tags: (src) = from a source, (read) = read off this unit just now, (inf) = my inference, untested.

## Answer first
- Calibrate ONE mode properly (Racing, OSD Display Color Space = sRGB, 6500K User gains over DDC, brightness over DDC, a vcgt curve
  for gamma). Every other mode gets white point and brightness only, because gamma is locked in some and one Windows curve cannot
  follow an OSD mode switch.
- Colorimeter correction: use the existing spectrometer-made CCSS for this exact monitor (two files in `ccss\`). No other correction is needed.
- Control: DDC/CI over dxva2 works for reads (read). Writes are untested. The loop needs one write test first (step 2).
- Modes cannot be switched over DDC (no VCP found), so the owner presses the OSD for every mode change.
- Needs the owner: moving the colorimeter, OSD presses (listed in section 6).

## 1. Claims checked

| Claim in reports | Result |
|---|---|
| modes.md: "no correction file found for this model" | WRONG, superseded: correction.md found two exact CCSS files. I confirmed the files exist, the header names `ROG PG27AQN`, and TFTCentral's 462 nm blue matches the 460 nm blue peak they report. Accuracy on this unit is untested. |
| DDC reads work on DISPLAY2 | CONFIRMED. I re-read now (`snapshots.jsonl`): 0x10=250/450, 0x12=100/150, 0x14=5, gains 100/100/100 of 150, 0x72=30720. Same as the earlier log. |
| 0x14=5 means 6500K, 0x72=0x7800 means gamma 2.2, 0x10 is about nits | UNVERIFIED inference. 0x14 values list in caps matches MCCS names (ddcutil vcpinfo). 250 of 450 for brightness is not an OSD percent (OSD default 42, TT) and 252 cd/m2 is TFT's default, so "nits" is plausible but only a write-and-measure test settles it. |
| 0xE0-0xFF could tell the mode | NO. Between my two reads 0xF9 went 52 to 53 on its own (read, `ddc-read.log` vs `snapshots.jsonl`), so at least some of these change by themselves. Do not use them to detect a mode. |
| No ASUS software installed, DisplayWidget Center probably unsupported | Accepted (control.md, ASUS spec pages). Not re-checked. |
| correction.md: use ACM + MHC2 for native gamut | NOT adopted. It targets the sRGB tone curve while the MSI is on gamma 2.2, is unproven on build 26300 with G-SYNC, and would put the two monitors on different colour paths. Section 2 explains the route used instead. |
| CCSS flag `DISPLAY_TYPE_REFRESH "YES"` is harmless | UNCERTAIN. With the i1Display Pro and a CCSS, that flag picks the instrument's refresh mode, which measures the refresh period and adjusts integration (doc_instruments.txt, i1d3 "Display Selections", about line 4426). At 360 Hz or under G-SYNC that may be less repeatable. I made `PG27AQN_WG_norefresh.ccss` and `PG27AQN_sRGBmode_norefresh.ccss` (only that one line changed to "NO") for a repeatability test (step 4). |

## 2. Modes and targets

Target everywhere: white D65 (x 0.3127, y 0.3290), 120 cd/m2 at the sensor spot, same as the MSI. Dark room. Variable Backlight Off
(its 24 zones would change white with patch size; factory default is Level 2, src TT), Dark Boost Off, Blue Light Filter 0, OD Normal
(irrelevant to colour), ULMB 2 off, HDR off for DISPLAY2.

| Mode | What is calibrated | Why |
|---|---|---|
| Racing (the main one) | White D65, 120 cd/m2 by DDC; gamma by a vcgt curve to a pure 2.2 power curve. Display Color Space = sRGB. | Gamma and colour temperature are adjustable; only six-axis is locked (MAN). Best base per TT. |
| Cinema, Scenery | White D65 and 120 cd/m2 by gains and brightness only. Gamma is locked (MAN), so it stays as the monitor made it. | Locked gamma means no OSD route to 2.2. |
| RTS/RPG, FPS | Measure first. If the OSD allows user colour temperature, same as Cinema. | Locks undocumented (modes.md). |
| sRGB mode | Measure only. | Locks temperature, brightness, contrast, gamma (MAN); TT says brightness is fixed near 125 nits. If its white is near D65 it is a fixed sRGB preset; if not, nothing can be done. |
| G-SYNC Esports | Skip. | TT: gamma 2.0, oversaturated. Does not exist on the ROG page (modes.md), so may not exist on this firmware. |

Colour space: sRGB, not Wide Gamut. Reason: games and the desktop are not colour managed, so the wide panel (124% of sRGB, src TFT)
would be oversaturated in Wide Gamut mode and a vcgt curve cannot fix that. The cost is the monitor's own sRGB space, which TFT
measured at 92.6% of sRGB (blue clamped). Decision gate in step 5: measure the primaries; the plan stays on sRGB space unless
it is clearly broken. Wide Gamut calibration is left out unless the owner wants HDR or P3 work.

Gamma: the "2.2" step measured 2.04 (src TFT). The 2.4 step may measure near 2.2 (inf). Step 6 measures both steps and keeps the one
nearest 2.2, then the vcgt fixes the rest. Note a vcgt is one curve per display, not per OSD mode. It is correct for Racing only.
Other modes get no curve unless the owner accepts loading a per-mode `.cal` by hand (`dispwin -d2 <mode>.cal`); there is no event
to load it automatically, so I do not plan it.

## 3. Control path per step

| Step | Path | Read-back |
|---|---|---|
| Pick mode, colour space, gamma step, Variable Backlight, Dark Boost, Blue Light Filter | OSD only (no VCP for mode; gassist `monitor_preset` is "not available", read) | `ddc-snapshot.ps1` shows 0x14, gains, 0x72 after each press; mode itself is not readable |
| Colour temperature preset to User | DDC 0x14 = 0x0B (caps list 0B and 0C, read) | 0x14 |
| White balance | DDC 0x16, 0x18, 0x1A (0 to 150, 100 default, read) | same codes |
| Brightness | DDC 0x10 (0 to 450, unknown scale) | 0x10, then colorimeter |
| Contrast | leave 0x12 = 100 | 0x12 |
| Gamma step | OSD (0x72 caps list 00, 78, FF; writing is unproven) | 0x72 |
| Gamma and grey correction | Argyll dispcal curve, installed by `dispwin -d2 -I` | `dispcal -d2 ... -z` verify, colorimeter |
| Persist | DDC "Save Current Settings" (cmd 0x0C in caps) or the OSD value stays by itself | power cycle then `ddc-snapshot.ps1` |
| gassist colour setters | NOT used. Unproven here, cannot read back. Last resort only. | none |

Black level (0x6C, 0x6E, 0x70) does not answer (read), so only gain is adjustable, not offset. Blacks stay at about 875:1 (src TFT).

## 4. Measurement loop (reuse what the MSI set already has)

Reuse unchanged: `..\calibration\cal-lib.ps1` (Read-Ti3, Inv3, Get-WhiteSolve), `quick.ti1` patch set, `solve-round.ps1`/`analyse.ps1` ideas.
Get-WhiteSolve turns measured white and primaries into next gains and caps the largest gain at 100. That fits here: gains
reach 150 but going above 100 only costs headroom; brightness (0x10) is re-trimmed last. `-GainExp` (2.0 for the MSI) is an
assumption about how gain maps to light; re-fit it from round 1 vs round 2.

New files (not written yet, because writing needs the DDC write function that the brief forbids me to run; these are small copies):
1. `ddc-pg.ps1`: copy of `..\ddc.ps1` with the device test changed to `\\.\DISPLAY2`. It has `-Set "16=95,18=98"` and read-back.
2. `measure-pg.ps1`: copy of `measure.ps1` with `-d2` and `-X <ccss>`; same `-c1 -Iw -P 0.5,0.5,1.5`. The sensor sits at the centre of
   DISPLAY2, which dispcal lists at 2560,0 (control.md / correction.md).
3. `calibrate-pg.ps1`: copy of `calibrate-round.ps1`: DDC set gains, measure, solve, write next gains. No GameVisual switch and no
   GI import (that was MSI software); the owner changes mode, the script waits for a Return.

Order of work for Racing:
1. Owner moves sensor to DISPLAY2 and sets OSD (section 6). Baseline `ddc-snapshot.ps1`.
2. DDC write test with the sensor not needed: set 0x14 = 0x0B, 0x16 = 95, read back, see the OSD reflect it, change back to 100, read
   back. Also test 0x10 up and down by 10 and read back. Stop here and report if a write is ignored, and fall back to OSD entry by the owner.
3. Warm up 30 minutes. Check ambient: sensor shaded, room dark.
4. Instrument check (about 5 minutes): measure white five times with `PG27AQN_sRGBmode__...a4b79ca9.ccss`, then five with the `_norefresh`
   copy, then five with the WG ccss and with a sibling (XG27AQM sRGBmode). Keep the refresh mode that repeats best (under 0.5% luminance
   spread). If the four CCSS files put white in different places by more than 0.002 in xy, note that as the correction uncertainty.
5. Primaries and greys with `quick.ti1` in sRGB space; check coverage against sRGB and TFT's published numbers (92.6% sRGB, blue clamped).
6. Compare gamma step 2.2 vs 2.4 from the 10 to 90% greys that Get-WhiteSolve already computes; keep the closer to 2.2.
7. Brightness: measure white at 0x10 = 250, then about 100 and 150; interpolate to 120 cd/m2 (inf: lands near 120 to 140).
8. Gains: rounds of measure and solve until white is within du'v' 0.002 of D65 (the MSI was solved to this level) or three rounds, then final brightness trim.
9. Gamma curve: `dispcal -v -d2 -X <ccss> -t6500 -b120 -g2.2 -qh -m -o ...` (`-m` skips the interactive monitor-control step because DDC already
   set white), then `dispread` and `colprof` as in correction.md section 3. Install with `dispwin -d2 -I`. Confirm `dispwin -d1` still holds the MSI curve.
10. Verify (`-z` verify run, plus a grey ramp look for banding: 8-bit with FRC, NVIDIA dithering unverified).
11. Persist: Save Current Settings or leave OSD value; power cycle monitor; snapshot again.
Then for each other mode: owner selects mode; snapshot (do the gains carry over per mode?); step 8 only, 3 rounds, no curve.

`-yn` is not an instrument mode for CCSS; with `-X` the CCSS supplies the instrument mode (doc_instruments.txt). The MSI scripts also pass `-X`, never `-y`.

## 5. Correction file

- Files: `ccss\ASUSTek_COMPUTER_INC_ROG_PG27AQN_sRGBmode__i1_Pro_2__a4b79ca9.ccss` for sRGB colour space (the one to use),
  `..._WG__...58f0de51.ccss` for Wide Gamut, plus the two `_norefresh` copies. Source: DisplayCAL database (correction.md section 1).
- Measured on an i1 Pro 2 in Dec 2022, one sample. It is not a measurement of this unit. After calibration, read the white
  against the MSI-calibrated white once with the same i1Display Pro to see they agree visually; if the owner ever has a spectrometer, remeasure.
- Output files per mode, kept in this folder: `.cal` (vcgt), `.icm` (profile), the gains JSON, `round-N.txt`, the `.ti3` logs.

## 6. What needs the owner

1. Move the colorimeter to DISPLAY2 centre, shade the sensor, when the MSI session is finished. The monitor faces away from the MSI so no reflections.
2. OSD presses (the OSD is the only way to set these): GameVisual mode (Racing first, others later), Display Color Space = sRGB,
   Variable Backlight = Off, Dark Boost = Off, Blue Light Filter = 0, gamma step (2.2, then 2.4 for the comparison), OD Normal. About 8 presses
   for Racing, then one mode change per extra mode.
3. HDR off and "Automatically manage color for apps" off for DISPLAY2 in Windows settings (this stops dispcal mis-detecting the screen, src lightillusion;
   I did not read their current state).
4. A yes before the first DDC write (step 2). A power cycle of the monitor for the persistence test.
5. A decision only if the sRGB space is clearly broken at step 5, or if the owner wants Wide Gamut/ACM later.

## 7. Risks

- DDC writes may be ignored in some modes (sRGB mode locks colour temp, brightness, contrast, gamma: MAN) or may not persist; caps strings of ASUS monitors can lie (control.md).
- Gains may be shared across modes or per mode; unknown until the snapshot test. If shared, per-mode white cannot differ and the other modes take whatever the shared gains give.
- Writing 0x14 to User may change an OSD mode's stored state (some firmware switches to User on a gain write).
- i1Display Pro with a CCSS that was made on one sample of the panel; refresh flag may hurt repeatability at 360 Hz.
- G-SYNC is on in windowed mode (read: gassist). Argyll's patch window might shift the VRR refresh rate; if repeatability is bad, the owner turns G-SYNC off in the NVIDIA panel during measurement (I will not call a gassist set).
- 8-bit + FRC panel: a vcgt may add banding (unverified).
- The vcgt belongs to Racing only; switching to Cinema or another mode while the Racing curve is loaded gives a wrong gamma there.
- Monitor unit-to-unit and warm-up drift: re-read 0x10 and the white after 30 minutes, and re-measure once a day later.
- Uniformity: measures the centre only; edge-lit IPS will differ at the edges, not corrected.
- Argyll `-d2` index is what correction.md found; `dispcal -D` listing should be re-checked at the start because Windows can renumber displays.

## 8. Could not determine

- Current OSD mode, colour space and gamma step (not readable); whether HDR/ACM are on for DISPLAY2; firmware version.
- Whether writes work, persist, and are per mode; the 0x10 scale in cd/m2; what 0xE0 to 0xFF mean.
- CCSS accuracy on this unit; whether the other four modes exist as named.
- RTINGS, Tom's Hardware, Monitors Unboxed, PCMonitors and Blur Busters pages (not read by the report author; I did not re-fetch them).
