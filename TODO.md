# TODO

Minor edge cases and later work, found while building the wizard.

- Uniformity at several points of the screen is not measured; `data/known-models.toml` has no entries (each needs a
  source), so "best screen wins" scores on the quick check alone.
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
