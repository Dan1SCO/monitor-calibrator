# monitor-calibrator

Portable monitor calibration kit: one Rust program on a USB stick that walks someone through calibrating their
monitors with an i1Display Pro / ColorChecker Display Pro, on Windows and on a Mac (Apple Silicon first). Stage 1 is
the command-line core; the egui wizard in `docs/ui-flow.md` comes next. Design: `docs/architecture.md`.

## Commands

- Run: `cargo run -- <detect|ddc-read|ddc-write|ddc-check|argyll-list|prepare-stick|analyse|solve|report|loader-state>`
- Format and fix: `cargo fmt`
- Lint and types: `cargo clippy --all-targets -- -D warnings`
- Mac type check from Windows: `cargo check --all-targets --target aarch64-apple-darwin`
- Test: `cargo test` (no tests written yet; the owner asks for them)
- Every check, as the commit hook runs them: `prek run --all-files`
- Fetch the pinned Argyll tools: `cargo run -- prepare-stick` (into `tools/`, ignored by git)

## Notes

- Never write to a monitor, install a profile or run dispcal/dispread while testing on the owner's PC; smoke tests are
  read-only (`detect`, `ddc-read`, `ddc-check`, `argyll-list`, `analyse`, `solve`, `report`).
- DDC writes go only through `Ddc::write_checked` (standard codes the monitor lists, never 0xE0-0xFF). Do not add a
  second write path.
- Data (monitors, targets, panel types, UI text) lives in `data/` and is read by generic code: add a monitor by adding
  `data/monitors/<model>.toml`, no rebuild. UI text is `data/ui/en.toml`.
- `reference/` is the copied seed knowledge from the owner's `msi-monitor-tools` (scripts, correction files,
  measurements). Read it before changing the solve or analysis; `reference/calibration/cal-lib.ps1` is the solve's
  original (`solve.rs` matches it; the saved `round-*.txt` came from an older version).
- Argyll display numbers are not Windows `DISPLAYn`: match by position (`argyll::match_display`).
- Mac: the Argyll arm64 build is native. Mac DDC (IOAVService / IOI2C) and ColorSync install are stage 2.
