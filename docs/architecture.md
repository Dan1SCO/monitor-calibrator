# monitor-calibrator: architecture

One Rust crate (library plus thin `main.rs`), platform code behind `cfg(windows)` and `cfg(target_os = "macos")`.
Screens are in `ui-flow.md`. UI words live in `data/ui/en.toml`.

## Decisions

| Area | Decision |
|---|---|
| GUI | `egui`/`eframe` (glow), one exe or .app, no WebView, plain wizard. Stage 2. |
| EDID | Windows: registry `Enum\DISPLAY\<hw>\<instance>\Device Parameters\EDID`, found from the DisplayConfig target's device path. macOS: `ioreg -k IODisplayEDID` matched to the CoreGraphics display by vendor and product; Apple Silicon lists no EDID, so the vendor, product and serial from CoreGraphics (and the name from `system_profiler`) stand in, and the monitor data files match on those. Own parser (`edid.rs`). |
| DDC Windows | dxva2 (`ddc/win.rs`), same calls as `reference/ddc.ps1`. |
| DDC macOS | Stage 2: Intel IOI2C, Apple Silicon private IOAVService (as m1ddc). Guided on-screen-menu steps are the fallback, so DDC is never required. Built-in screens: brightness by hand. |
| DDC safety | `Ddc::write_checked` is the only write path. Standard codes 0x10 0x12 0x14 0x16 0x18 0x1A 0x72, only if the monitor's capability string lists them (and its data file allows them), read-back after each write. Never-write list: 0x04 0x05 0x08 0x60 0xCA 0xCC 0xD6 0xE0 0xE1 0xEB 0xEC and everything from 0xE0 up. |
| Measuring | ArgyllCMS child processes (`dispcal`, `dispread`, `iccvcgt`, `dispwin`), `ARGYLL_NOT_INTERACTIVE=1`, newlines on stdin, output streamed. |
| Argyll bundling | `prepare-stick` downloads the pinned builds listed in `data/tools.toml` (Windows x64, macOS arm64 native, macOS x64), checks SHA-256, unpacks `bin/` and `ref/` into `tools/<platform>/`, writes `tools/ARGYLL-NOTICE.txt` (AGPL notice and source URL). |
| CCSS | Monitor data file `ccss`, then panel type (`data/ccss/panel-types.toml`), then optional online lookup (stage 3), else a visible warning. |
| Profile install | Windows: `dispwin -I` per user, calibration loader on. macOS: `~/Library/ColorSync/Profiles` plus `ColorSyncDeviceSetCustomProfiles` (stage 2), `dispwin -I` as fallback. No admin; if a step needs one the UI says so. |
| Data | TOML read by generic code: `data/monitors/*.toml`, `targets.toml`, `known-models.toml` (entries without a source are dropped), `ui/en.toml`. |
| Toolchain | `rust-toolchain.toml` pins 1.99.1 with the Windows and both macOS targets. Dependencies pinned exactly. No crate with a C build script, so the Apple targets check from Windows. |

## Stick layout

```
monitor-calibrator.exe     Monitor Calibrator.app     OPEN-ON-MAC.txt   README.txt
tools/win  tools/mac-arm64  tools/mac-x64      Argyll bin/ and ref/, ARGYLL-NOTICE.txt
data/       tools.toml targets.toml known-models.toml ui/en.toml monitors/ ccss/
results/<monitor-id>/<yyyy-mm-dd_hhmm>/   backup.json run.log *.cal *.icm *.ti3 assessment.json report.html
```

`monitor-id` is the EDID vendor, product and serial; identical monitors with a placeholder serial get the system
instance id appended.

## Modules (`src/`)

`edid`, `display/{win,mac}` (list, refresh, best refresh, HDR), `ddc/{mod,win,mac}` (caps, policy, read, checked
write, backup, restore), `argyll` (runner, display and instrument lists, argument sets, wrappers), `ti3`, `solve`
(gain solve from `cal-lib.ps1`), `analyse` (white, gamma, contrast, gamut), `loader` (Windows calibration loader
guard), `prechecks`, `data`, `paths` (stick root from the exe location), `results`, `report`, `prepare`.
Stage 2 adds `app/` (egui wizard), `state`, `assess/`, `matching/`, `undo`, the Mac DDC and ColorSync install.

## Wizard states

Detect, pick displays, pre-checks, warm-up, room light, backup, monitor setup (DDC or guided), assess before,
reference choice (matching), white and brightness solve, calibrate, refine (`dispcal -u` then `iccvcgt -i`), install,
verify (own `dispread` run, never `dispcal -z`), report, done. Undo from `backup.json` at any point. The Windows
loader is paused during measuring and always switched back on.

## Pre-checks

Common: refresh at the best rate, warm-up, panel traps from the monitor file (OLED dims static patches, local
dimming, wide gamut without an sRGB mode), black-on-black versus black-on-white dimming test. Windows: HDR and
advanced colour off. macOS: HDR/XDR on built-in screens; True Tone, Night Shift and automatic brightness off while
measuring and back on after.

## Matching

(a) Measure a trusted reference screen (white, brightness, tone curve, with the right correction for its panel) and
use it as the target of "Match another screen". (b) Best screen wins: score each screen from a short assessment plus
sourced facts in `known-models.toml`, explain in plain words, let the user override. (c) Match only what is physically
possible: if a screen cannot reach the reference's brightness or gamut, match white and tone curve as closely as it
can and say so. The report records what was matched to what.

## Build stages

1. Scaffold and read-only core (this commit): detection, DDC reads and policy, Argyll runner and wrappers, solve,
   analysis, results writer, report, `prepare-stick`, CLI.
2. Wizard, calibrate / verify / install / undo on Windows, Mac DDC and ColorSync install, `.app` packaging with `lipo`.
3. Assessment, matching, drift, online correction lookup, monitor files for the Samsung and LG.
