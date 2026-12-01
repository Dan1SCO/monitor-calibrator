# TODO

Minor edge cases and later work, found while building the wizard.

- `Backup.previous_profile` is never filled, so undo removes the new profile but cannot put the old one back.
- Live brightness and white readings each start a dispread, so they update every few seconds, not twice a second.
- The `spotread` path for a screen not connected to the computer (`jobs::read_spot`) is untested.
- `s_progress` lists the four stage keys that are also in `data/pipeline.toml`.
- Windows: pausing the calibration loader needs an administrator; the run carries on and notes it. An admin button
  before measuring would remove the note.
- Mac, built but never run on hardware: Apple Silicon DDC (`ddc/mac.rs`, needs one external monitor to test; with
  several external monitors it refuses), the ColorSync install and undo (`colorsync.rs`), and the universal `.app`
  (`package-mac-app` with two `--bin`; only a single-architecture app was built here).
- Mac: Intel DDC (IOI2C) and HDR/XDR state are not built; Intel Macs get guided menu steps.
- The Mac CI job `mac-app` builds the universal app but does not upload it (no verified pin for an upload action).
- Inter and Phosphor fonts (the built-in fonts are used), the line drawings in `data/pictures/`, the Figma frames.
- `data/known-models.toml` has no entries yet; every entry needs a source.
- The `ref_limits` brightness reach is an estimate from the DDC maximum.
