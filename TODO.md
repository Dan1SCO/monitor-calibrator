# TODO

Minor edge cases and later work, found while building the wizard.

- `Backup.previous_profile` is never filled, so undo removes the new profile but cannot put the old one back.
- Live brightness and white readings each start a dispread, so they update every few seconds, not twice a second.
- The `spotread` path for a screen not connected to the computer (`jobs::read_spot`) is untested.
- `s_progress` lists the four stage keys that are also in `data/pipeline.toml`.
- Windows: pausing the calibration loader needs an administrator; the run carries on and notes it. An admin button
  before measuring would remove the note.
- Mac: DDC (IOAVService, IOI2C), ColorSync's own profile call, the `.app` with lipo, HDR/XDR state.
- Inter and Phosphor fonts (the built-in fonts are used), the line drawings in `data/pictures/`, the Figma frames.
- `data/known-models.toml` has no entries yet; every entry needs a source.
- The `ref_limits` brightness reach is an estimate from the DDC maximum.
