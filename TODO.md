# TODO

Minor edge cases and later work, found while building the wizard.

- Stage F (signal check, Extras screen) opened no capture device and measured nothing. The check ran on frames made by
  ffmpeg from the wedge picture (yuyv422 video range, full range, nv12 at 1280x720, a clipped copy, the wedge's own
  Rec. 709 video decoded back) and on made-up ones. Never run: `signal-capture` against a real device (`signal-devices`
  listed the owner's "Elgato 4K Pro" on this PC; the Pengo grabber was not plugged in and no device was opened), the
  frame-picking filter (`select=eq(n\,19)`, no conversion of the output format) on a real DirectShow or AVFoundation
  device, the MJPEG fallback (`-vcodec mjpeg`, its Y plane read as full range, shown as less certain), and a device name
  with a quote or colon in it (`-i video=<name>` on Windows, `<name>:none` on a Mac). A Mac is asked for a frame rate by
  AVFoundation and none is given (the device's default): untested. DirectShow devices are often exclusive, so a
  streaming program that holds the grabber blocks the check (the error says what ffmpeg answered).
- Signal check limits to tune on a real run: the 16 codes, the 6-code tolerance, the dark pair (0, 8) and light pair (248,
  255) merge share of 0.5, a minimum span of 60, all in `data/signal.toml`. It cannot tell HDR, the colour format the
  source chose (the grabber's own 4:2:2 hides it) or what a console sends before the capture device; no brand's menu
  names are given for the fix, only "limited" and "full".
- ffmpeg: pinned only for Windows (GyanD essentials 9.1, SHA-256 in `data/tools.toml`, 110 MB on the stick). A Mac has no
  pinned build (the one known source for arm64 static builds refused downloads and none is signed and versioned); the
  program uses Homebrew's `/opt/homebrew/bin/ffmpeg` or `/usr/local/bin/ffmpeg`. `NSCameraUsageDescription` is in
  `stick/Info.plist`: the first capture on a Mac asks for camera access for the app, which was not run.
- The Extras screen and the card on a finished screen come from `data/extras.toml`; the done screen's "Next screen:" button
  shows no name only in a screenshot run. `docs/screens/` holds a picture of every step at 1000x720 and `-phone` at
  360x640 (the long ones taller); the done, finish, signal and television pictures use made-up inputs set only in
  screenshot runs (`MC_SHOT_DONE`, `MC_SHOT_SIGNAL`, `MC_SHOT_TV`).

- Stage E (TV mode) never touched a TV or a screen and measured nothing: network control is built behind the guarded link but
  this build can only make the dry-run transport (`Live` is written from bscpylgtv, Sony's REST reference and the Samsung IP
  Control reference, never run: LG's registration and wss, Sony's HTTP and ADB, Samsung's HTTPS and certificate pin). The
  first real run is read-only (the backup) on one TV, then the one harmless write (a backlight step and back).
- TV mode, not done: the Sony patch APK (needs the Android SDK; `adb.patchapp` installs a file named in `tv.toml` that does not
  exist yet), the Samsung `.wgt` (signed with the owner's Tizen certificate, `data/tv/apps/patch-web` is its source), LG's
  own developer-mode app (`appinfo.json` is there, no packaging), Samsung's white balance, gamma, Game mode and Input Signal
  Plus (no setter on a consumer set: guided), every LG calibration upload (never sent: outside the allow-list, brick
  warning), Sony DDC (Calman for BRAVIA's protocol), HDR patches on a TV, the Windows or macOS output range and colour format
  (the program never changes the graphics card; the range verdict reads, a guided fix is shown).
- TV mode, unchecked numbers: the `-P` scale of Argyll for a 10% window. Argyll's manual says the default window is "sized
  appropriately for the type of instrument, or 10% of the width of the display if the display size is unknown"; the kit
  takes 10% of the width in the screen's shape (scale = sqrt(0.10) / 0.10 = 3.16), but the instrument-dependent size and the
  shape are not in the manual, so the computer's patch and the stick's PNG window (10% of the area) may differ until a
  photograph of the first real patch says otherwise (`argyll_default_width` in `patterns.toml`). The range verdict's shares (crush 0.08, lift 0.02), the meter's bands (1.5, 3.5, 7 percent against green), the settle time,
  the LG settings' ranges (tint, sharpness, white-balance gains), Sony's picture-mode and value lists (read from the TV's
  `candidate` first), the Samsung picture-mode names. `spotread` kept open between readings (`tv/live.rs`) is written from
  `jobs::read_spot` and never run: it may need another key press for the colorimeter's own calibration.
- TV mode, put-back: LG writes name the picture mode and input, so a put-back reaches the same one; Sony and Samsung write to
  what the TV shows now, so a put-back is refused when the TV shows another input or mode. The change log keeps no secrets.
- Small screens: the generic small-screen model is chosen under 11 inches when nothing else matches; a portable that reports no
  size in its EDID is not recognised as small (the person can still pick the panel type).
- The command line's clap code needs an 8 MB main stack in a debug build on Windows; `build.rs` asks the linker for it, so
  it works from any folder (a `.cargo/config.toml` is read only when cargo runs inside the project).
- Stage D never ran on hardware or measured: the HDR patch window showed one dim patch for a second on a small rectangle
  (SDR screen, HDR off) and nothing more; the HDR readings (`spotread` per patch, about 31 reads) have never run, so the
  settle and rest times, the 10 % peak window and the clip and roll-off tolerances are first guesses. The colorimeter's
  top (about 1000 cd/m2) and the 20 mm sensor size in `hdr.toml` are the owner's figure and a guess.
- HDR: the owner's own HDR profile on the first X50 ("X50 True Black 500.icc") is an MHC2 profile with a non-identity
  matrix. Readings taken while a correcting profile is on are marked ("through") and no new profile is made from them; the
  kit does not yet take that profile off for the run and put it back (that needs a logged temporary change like the
  loader pause). Until then, take the profile off the screen's HDR list by hand before measuring. The patch window ends
  on a mouse click on Windows; a Mac window has no click-to-stop yet.
- HDR profile: written and parsed (Windows opens it as valid with an MHC2 tag; the tag order and layout follow the owner's
  own MHC2 profiles in the colour folder) but never installed or associated, by instruction. Whether
  `ColorProfileGetDisplayDefault(..., CPST_EXTENDED_DISPLAY_COLOR_MODE)` is the list `associateAsAdvancedColor` writes is
  read on this PC (it returns the owner's "X50 True Black 500" profile) but its write side is untested. The profile
  carries no tracking correction (identity curves): a correction from the PQ readings is not built.
- macOS HDR window: raw Objective-C and Core Graphics calls (a 16 bit PQ image on a layer with extended range, put up on
  the main thread); compiled and clippy-checked on the Mac, never opened. macOS tone-maps what it is given, so the readings
  are what the Mac shows, not what the panel could do.
- Console helper: the Xbox's three numbers come from memory of the app (not checked against a Microsoft page); the PS5 has
  no published slider-to-nits mapping, so none is given.
- 3D LUT: made and checked from a made-up profile (a matrix profile with a raised black) and Argyll's reference profiles,
  never from a real measured profile of the owner's screens. "LUT for PushFPS" is video range in, full range out (`-e t -E n`),
  from the owner's earlier PushFPS notes (PushFPS assumes limited range from the PS5 capture and outputs to the desktop
  path); where PushFPS applies the table (so whether its input is video range) and which sizes it loads were never
  determined there, so the 16/235 and 0/255 ramp test is still to do. The check's expected values are worked out in the
  program (not with `colverify`), and the sRGB-curve expectation was fitted to Argyll's own output, so for that curve the
  check is not independent; the BT.1886, 2.2 and 2.4 formulas were written first and matched. The madVR file is 100 MB and was only checked for its marker and
  size. The check cannot show what the screen does.
- Stage C extras never ran on hardware or measured (by instruction): `spotread -a` (its exact output line is taken from
  Argyll's source from memory; the parser needs a lux figure after "Ambient" so a wrong line fails safe), the before and
  after toggle (`dispwin -c`, `-L`), the day and night switch, `curves` reload, the refresh writer through the engine and
  batch mode's auto-advance. `check-setup` and the gamut chart did run read-only on the PC.
- Mac: `dispwin -V` reads back what the OS was given, so on M5 Pro, M5 Max and MacBook Neo a "loaded" answer is not proof;
  a measured grey through the OS curves is not built. True Tone and Night Shift still cannot be read.
- The before and after picture is drawn from shapes in `data/compare.toml` (no image decoder, no photo); a real photo
  needs a pure-Rust decoder crate.
- The PC reports a third screen (an X50) at 59 Hz of 360 Hz with no profile of its own: left as found.
- Stage B extras never ran on hardware (by instruction): the evenness points (`dispread -P`), the self-check
  reading, the fine-tune patches on two screens and its gains and calibration routes. Their maths ran on the saved
  `.ti3` files and made-up readings only. The patch positions of the evenness ring on the screen are approximate.
- The fine-tune's brightness and white loops show the Changes card before they change anything; its Apply button itself
  only stores the by-eye white.
- The self-check does not compare the monitor's DDC values with the saved ones (references hold none yet).
- Best-screen ranking uses evenness from this visit or the screen's history; the quick check itself does not run it.
- The BT.1886 tolerances (1.5 and 3.0 L*) and the reminder days are first guesses to tune on real runs.
- Phone width: two bottom-bar buttons crowd "Back" at 360 wide; the step strip overlaps a long screen name.
- `data/known-models.toml` has cited entries for the Apple laptops, the MSI X50, the PG27AQN, LG 45GR95QE and 27GN950
  only; other models score on the quick check alone.
- The Changes card, undo sheet (confirm held for `confirm_hold_ms`, measured from the press), per-row "Put back" and
  "Redo", "Something looks wrong?" and the start-up recovery (with a preview left on "how it was") are egui windows
  (`src/app/changes_ui.rs`) over the engine; they were drawn with made-up rows (`gui --shot changes_card`, `undo_sheet`,
  `wrong_list`) and never run against a device. The start-up put-back runs on the window's own thread (a few seconds
  with the screen list read again), not as a job. The friendly-name rename has no screen yet.
- Batch mode no longer runs unattended: each brightness, white and install job waits for its Changes card on every
  screen. One card for all ticked screens at the start of a batch would bring that back.
- TV: the window's TV path confirms by printing a card (fine for the dry-run link). It must get a real card in the
  window before `tv::link::Live` is ever built. The Sony pattern app's `on` steps have no `adb connect` before the install.
- Not run on hardware (by instruction): the profile install and its read-back (`writers::ProfileWriter`), put-back and
  redo of a profile, and the refresh-rate writer (the screens step's button goes through the engine). The read-back of
  the system's default profile is asked again five times 0.4 s apart and then fails the change (a note only on a chip
  where `setup-check.toml` says the read-back is no proof): if a real install is slower or never reports itself that
  way, tune `PROFILE_REREADS` in `writers.rs`.
- Windows installs with `dispwin -I`, so the installed file is named as the stick copy but the OS-level install is
  untested with a name containing the middle dot (the colour tools opened such a file name in a read-only check).
- PG27AQN: the research pick is the Wide Gamut file (58f0de51) but the kit's data file keeps the sRGB-mode file the
  owner calibrated with; switch both the file and the menu step together to follow the research.
- Samsung, LG and Mac models without a library EDID code are matched by name (and the Mac by its own model name);
  the 2023 MacBook Pro chip and dad's models are still to be read.
- Windows: pausing the loader and the shield button need an administrator; running every measurement through the
  elevated step would enforce the pause for a normal user.
- Mac, read and built but not run on a Mac with an external monitor: DDC reply checksum (seed 0x50, from the DDC/CI
  standard), the Apple Silicon EDID stand-in (ids from CoreGraphics and `system_profiler`), ColorSync profile
  install, switch-back to the earlier profile, and overlay positions (points). True Tone and Night Shift cannot be
  read without private calls, so they stay a reminder.
- `dispread -k` with the program's own straight-line `linear.cal` (brightness and white loops) is parsed by Argyll
  (checked with `iccvcgt`) but has not run in a measurement.
- Live brightness and white readings each start a dispread, so they update every few seconds, not twice a second.
- The `spotread` path for a screen not connected to the computer (`jobs::read_spot`) is untested.
- `s_progress` lists the four stage keys that are also in `data/pipeline.toml`.
- Windows: pausing the calibration loader needs an administrator; the run carries on and notes it. An admin button
  before measuring would remove the note.
- Mac, built but never run on hardware: Apple Silicon DDC (`ddc/mac.rs`, needs one external monitor to test; with
  several external monitors it refuses), the ColorSync install and undo (`colorsync.rs`), and the universal `.app`
  (`package-mac-app` with two `--bin`; only a single-architecture app was built here).
- Mac: Intel DDC (IOI2C) is not built; Intel Macs get guided menu steps. `x86_64-apple-darwin` std is not installed on
  the owner's machines, so only CI (`mac-app`) compiles that target.
- The Mac CI job `mac-app` builds the universal app but does not upload it (no verified pin for an upload action).
- Inter and Phosphor fonts (the built-in fonts are used), the line drawings in `data/pictures/`, the Figma frames.
- The `ref_limits` brightness reach is an estimate from the DDC maximum.
