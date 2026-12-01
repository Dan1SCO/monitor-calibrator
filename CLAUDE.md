# monitor-calibrator

Portable monitor calibration kit: one Rust program on a USB stick that walks someone through calibrating their
monitors with an i1Display Pro / ColorChecker Display Pro, on Windows and on a Mac (Apple Silicon first). The core is
the library with a command-line; the egui wizard (`src/app/`, screens of `docs/ui-flow.md`) opens when the program runs
with no command. Design: `docs/architecture.md`.

## Commands

- Run the window: `cargo run` (or `cargo run -- gui`). Check one screen without clicking:
  `cargo run -- gui --shot <step> <png>` (add `--size 360x640` for a phone). A shot run never measures. Do not use a
  step that measures on the owner's PC unless the run is the shot mode: the `brightness` and `white` screens read the
  colorimeter by themselves outside it.
- Commands: `cargo run -- <detect|ddc-read|ddc-write|ddc-check|argyll-list|prepare-stick|analyse|solve|report|loader-state|flow-check|progress-replay|enable-loader>`
- Format and fix: `cargo fmt`
- Lint and types: `cargo clippy --all-targets -- -D warnings`
- Mac type check from Windows: `cargo check --all-targets --target aarch64-apple-darwin`
- Test: `cargo test` (no tests written yet; the owner asks for them)
- Every check, as the commit hook runs them: `prek run --all-files`
- Fetch the pinned Argyll tools: `cargo run -- prepare-stick` (into `tools/`, ignored by git)

## Notes

- Never write to a monitor, install a profile or run dispcal/dispread while testing on the owner's PC; smoke tests are
  read-only (`detect`, `ddc-read`, `ddc-check`, `argyll-list`, `analyse`, `solve`, `report`, `flow-check`,
  `progress-replay`, `gui --shot`). `enable-loader` changes Windows and is what the shield button runs.
- The step order is `data/flow.toml`, the run settings and progress stages `data/pipeline.toml`, trusted-screen kinds
  `data/reference-kinds.toml`, patch sets `data/patches/*.ti1`. Screens are in `src/app/screens.rs`, one method per
  step id, the bottom bar in `App::bar`. Long jobs are in `src/jobs.rs` (worker threads, one at a time: one
  colorimeter). The egui here is 0.37 (`App::ui`, `Panel`, `ctx.request_screenshot`); icons are drawn, the built-in
  fonts lack the tick and warning glyphs.
- DDC writes go only through `Ddc::write_checked` (standard codes the monitor lists, never 0xE0-0xFF). Do not add a
  second write path.
- Data (monitors, targets, panel types, UI text) lives in `data/` and is read by generic code: add a monitor by adding
  `data/monitors/<model>.toml`, no rebuild. UI text is `data/ui/en.toml`.
- `reference/` is the copied seed knowledge from the owner's `msi-monitor-tools` (scripts, correction files,
  measurements). Read it before changing the solve or analysis; `reference/calibration/cal-lib.ps1` is the solve's
  original (`solve.rs` matches it; the saved `round-*.txt` came from an older version).
- Argyll display numbers are not Windows `DISPLAYn`: match by position (`argyll::match_display`).
- Mac: the Argyll arm64 build is native. Apple Silicon DDC (`ddc/mac.rs`, IOAVService) and the ColorSync install
  (`colorsync.rs`) are built but never run against an external monitor; Intel Macs get guided menu steps. Argyll comes
  only from `tools/<platform>/bin` (or `MONITOR_CALIBRATOR_ARGYLL`): a smoke test on a PC without the tools folder
  sets that variable.
- Every installed profile is named `<monitor-id>_<run folder name>.icm` and never overwrites a file; the person's own
  profile is saved in `backup.json` and put back by undo.
- The calibrate, verify, install, brightness and white jobs have never been run against a real monitor (by instruction
  on the owner's PC): the first run on a monitor with the colorimeter is their test.
