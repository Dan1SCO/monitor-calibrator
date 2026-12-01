# monitor-calibrator

**The rule every feature is judged by** (the owner's words): "this is supposed to be intelligent professional app meant
for calibrating any modern brand tv or monitor i come across and the settings have to stick even after i remove the usb
from the laptop or disconnect from tv everything just has to work seamlessly". So: a visiting screen keeps the whole
result in its own memory (no profile as the fix); a resident screen gets its settings first, then a profile copied into
the OS's own store and loaded by the OS's own loader; nothing of the kit must exist afterwards; anything that would be
lost when the kit leaves is named with its fix. What is built and what is still open is in `TODO.md`.

**Two more rules every addition must pass.** (1) Elegant and easy: the main path stays one choice, Calibrate; checks run
by themselves as one quiet progress line and speak only when a person must act, with one action; at most one question per
screen, with a default chosen; no options page (the kit decides from data and says what it chose behind "Details" in the
report); Extras stays about eight entries; a feature that cannot be invisible or one tap is cut or parked in `TODO.md`.
Taps and questions from opening to "Saved in the monitor" are counted for a known screen, an unknown screen and a TV, and
a rise is a regression to justify (counts: not yet recorded, see `TODO.md`). (2) Two layers, fixed order: the screen's own
controls first as far as they go (measured), then the platform's own colour management carries the rest (Windows,
macOS, Linux native loaders, bound to the unit, never needing the kit running; one per-user startup entry only where no
native loader works without admin); the report says which layer did what. (3) Capability, not brand, is the root:
the plan comes from what this screen answers (identity, control paths, which controls really move the picture, panel
kind from readings); a library entry only adds knowledge, and the flow finishes on a screen with no control path or one
the kit has never heard of. Every fact keeps its source, trusted in this order: this unit's measurement, a verified
library entry, published data for the model (a first guess only, never written blind), inference from EDID and readings.

**Deliberately left out** (do not re-add): spectrometer meter-matching, a resident profile loader that keeps running, LG
full DDC reset and anything through service menus, scheduled unattended self-calibration, a phone, Chromecast or AirPlay
as a pattern source (not bit-accurate), Dolby Vision config upload, very large LUTs, soft-proofing, and any wall of expert
settings (gamma formula, delta E formula, LUT size, window size stay the kit's decision). Warm-up, settle and a
picture-mode reset are not hidden: each shows as one plain line while it is active.

Portable monitor calibration kit: one Rust program on a USB stick that walks someone through calibrating their
monitors with an i1Display Pro / ColorChecker Display Pro, on Windows, macOS (Apple Silicon first) and Linux. Double-click
from the USB stick opens a startup choice: **Portable mode** (run straight from the drive, nothing installed) or
**Install on this computer** (per-user app, data, platform colour tools, OS launcher, optional sign-in check, no admin;
`src/install.rs`, `src/app/install_ui.rs`, `data/install.toml`, CLI `install-status`, `install`, `uninstall`). The core is
the library with a command-line; the egui wizard (`src/app/`, screens of `docs/ui-flow.md`) opens when the program runs
with no command. Design: `docs/architecture.md`.

## Commands

- Run the window: `cargo run` (or `cargo run -- gui`). Check one screen without clicking:
  `cargo run -- gui --shot <step> <png>` (add `--size 360x640` for a phone; besides the steps, `changes_card`,
  `undo_sheet` and `wrong_list` draw the three change windows with made-up rows; `power_test`, `power_test_wait`,
  `setup_lost`, `since`, `fingerprint` and `fingerprint_lost` draw the make-it-stick screens with made-up readings; `MC_SHOT_SCROLL=<points>` scrolls a
  long screen to the part to look at). A shot run never measures. Do not use a
  step that measures on the owner's PC unless the run is the shot mode: the `brightness` and `white` screens read the
  colorimeter by themselves outside it.
- Commands: `cargo run -- <detect|ddc-read|ddc-write|ddc-check|argyll-list|prepare-stick|analyse|solve|report|report-demo|check-screen|loader-state|flow-check|progress-replay|enable-loader|library|changes|profile-title|observers|references|validate|evenness|reminders|meter-check|fine-tune|ambient|check-setup|persist|startup-check|power-test|gamut|apple-fine-tune|day-night|switch-profile|lut-options|lut|hdr-info|hdr-plan|hdr-analyse|hdr-profile|hdr-window|tv-guide|tv-patterns|tv-wb|tv-range|tv-plan|tv-guard|tv-cleanup|small-check|signal-devices|signal-wedge|signal-analyse|signal-capture>`
  (`library`, `changes` and the extras' commands from `observers` on only read or compute from numbers;
  `check-screen` shows patches on one screen and reads the colorimeter, changing nothing;
  `profile-title` edits the one profile file named; `switch-profile` changes a screen and only says what it would do
  without `--apply`; `persist` and `startup-check` only read, and `startup-check --apply` puts back through the engine;
  `power-test` only reads screens and writes `Displays/persist.json`)
- Format and fix: `cargo fmt`
- Lint and types: `cargo clippy --all-targets -- -D warnings`
- Mac type check from Windows: `cargo check --all-targets --target aarch64-apple-darwin`
- Test: `cargo test` (no tests written yet; the owner asks for them)
- Every check, as the commit hook runs them: `prek run --all-files`
- Fetch the pinned Argyll tools: `cargo run -- prepare-stick` (into `tools/`, ignored by git)

## Notes

- Never write to a monitor, install a profile or run dispcal/dispread while testing on the owner's PC; smoke tests are
  read-only (`detect`, `ddc-read`, `ddc-check`, `argyll-list`, `analyse`, `solve`, `report`, `flow-check`,
  `progress-replay`, `library`, `changes`, `check-setup`, `persist`, `startup-check` without `--apply`, `gui --shot`).
  `power-test` also changes no setting, but it records what it reads (in `Displays/persist.json`) and counts a test
  only when the monitor really was switched off, so run it only on that. `enable-loader` changes Windows and is what the shield button runs.
- The step order is `data/flow.toml`, the run settings and progress stages `data/pipeline.toml`, trusted-screen kinds
  `data/reference-kinds.toml`, patch sets `data/patches/*.ti1`. Screens are in `src/app/screens.rs`, one method per
  step id, the bottom bar in `App::bar`. Long jobs are in `src/jobs.rs` (worker threads, one at a time: one
  colorimeter). The egui here is 0.37 (`App::ui`, `Panel`, `ctx.request_screenshot`); fonts are the system's own
  (Segoe UI, SF Pro) with hinting, and the type scale, from `data/ui/look.toml`; `strong()` only colours text, use
  `theme::Semibold`. Icons are drawn. `gui --shot` also takes `--scale 1.5` (a 150 % screen) and `--theme light|dark`.
  The report (`src/verdict.rs` model, `src/report.rs` HTML, words and limits `data/report.toml`) is drawn from measured
  analyses only; `report-demo` renders it from the owner's real readings in `data/demo/`, then
  `npx -y -p playwright@1.65.1 node scripts/report-pictures.mjs` takes `docs/screens/report/` from those same files and
  fails when a page scrolls sideways at 320 to 1280 wide or "For the curious" does not open.
- Every change to a device (monitor DDC, colour profile, Windows loader, refresh rate) goes through the safe-change
  engine (`src/changes.rs`, writers in `src/writers.rs`, rules in `data/safe-change.toml`): snapshot, plan against the
  class allow-list, one Changes card, apply one at a time with a read-back, log in `Displays/<Name>/Backups/change
  log.json`. Undo (`src/undo.rs`) reads that log. `Ddc::write_checked` is the only raw DDC write and `Ddc::save_checked`
  (MCCS "Save Current Settings", command 0x0C, sent only when the monitor's `cmds(...)` lists it) the only raw save;
  only `writers::DdcWriter` calls either (standard codes the monitor lists, never 0xE0-0xFF). Do not add a second write
  path. The save is a step of the engine, not a card row: `Applier::finish` (also run by `apply` itself when no row is
  set by measuring, and by a put-back or redo) sends it under the writer key `ddc_save` (not `ddc:0x0C`, which is a
  different monitor code), logs it as its own `action_only` row, reads every written value back, and returns `Kept`.
  A job that adjusts by measuring calls `ap.finish()` when its loop ends.
  `Plan::confirm` needs the proof `Card::confirmed()` makes (bound to what the card showed); a job gets its card shown
  through `jobs::Gate` (the window's `changes_ui.rs`, or the command line's printed card), and the plan is built again
  after the answer and must still match. A put-back asks for the sheet's button held (`undo::Deliberate`, measured in
  the window). The loader pause and the before/after toggle write their log row first and change nothing without it.
- A screen's key (names, folders, logs) is its monitor id, plus its connection when the serial is a placeholder
  (`Naming::screen_key`, `placeholder_serials` in `naming.toml`: the two MSI X50s share one id). `Displays/names.json`
  keeps the name given to each key the first time it is seen (`naming::assign_names`, also used by the command line).
  The tone curve is decided per screen (`[[tone]]` in `data/ambient.toml`: a MacBook Air is always 2.2, a MacBook Pro's
  2.4 goes through its preset or Fine-Tune and the profile keeps 2.2).
- Make it stick (`src/{persist,drift,power_test,persist_cli}.rs`, `src/app/stick.rs`, `data/persist.toml`): each monitor's
  strategy for keeping what the kit set (`ddc_save`, `auto`, `osd_confirm`, `vendor_app`, `os_side`) is chosen from data:
  brand defaults in `persist.toml`, a `[persist]` section in a library model, panel or `data/monitors/<model>.toml`
  over them, and what the power test learned on the unit (`Displays/persist.json`, keyed by `Naming::screen_key`) over
  all. Snapshots and log rows say who keeps a setting (`Keeper`: the monitor or this computer). The window runs "Check
  my setup" once when it opens: calibration not on the screen, refresh rate below the best, and monitor settings that
  differ from what the change log says the kit last left (`drift.rs`, expected values from the log, never from the
  snapshot taken before a change), each with one button (`Fix::Curves`, `Fix::Refresh`, `Fix::PutSettingsBack`: one
  Changes card, then the save). Screens are found by key (`Naming::find`), never by the system's display number. The
  opt-in "Put my settings back when I sign in" is stored and off by default; the sign-in entry itself is not built (TODO).
- Data lives in `data/` and is read by generic code, no rebuild. The monitor library is `data/library/` (models by EDID
  or name, panels, correction files, `rules.toml`, `picks.toml`; schema in its README); `data/monitors/<model>.toml` is
  the kit's own hardware findings laid over a library model (`library = "<brand>/<model>"`). Names and patterns are
  `data/naming.toml`; UI text is `data/ui/en.toml`. `cargo run -- library` checks the library.
- `reference/` is the copied seed knowledge from the owner's `screen-lab` (`Documents\screen-lab`; scripts, correction files,
  measurements). Read it before changing the solve or analysis; `reference/calibration/cal-lib.ps1` is the solve's
  original (`solve.rs` matches it; the saved `round-*.txt` came from an older version).
- Argyll display numbers are not Windows `DISPLAYn`: match by position (`argyll::match_display`).
- Mac: the Argyll arm64 build is native. Apple Silicon DDC (`ddc/mac.rs`, IOAVService) and the ColorSync install
  (`colorsync.rs`) are built but never run against an external monitor; Intel Macs get guided menu steps. Argyll comes
  from `MONITOR_CALIBRATOR_ARGYLL`, else `tools/<platform>/bin`, else an install on PATH (`paths::argyll_found` says
  which; `argyll-list` and `check-setup` print it).
- Names people see come from `data/naming.toml` and `src/naming.rs`: a friendly screen name (library, renamable once,
  kept in `Displays/names.json`), profile title `<Name> · <Target> · <D Mon YYYY>`, profile file `<Name> · <Target> ·
  <YYYY-MM-DD>.icm` (" 2" when taken, on the stick or in the system folder), backups `<date time> before <action>.json`,
  reports `<date> <Target>.html`. No ids or hashes are shown. The colour tools get only the ASCII title (they turn the
  middle dot into `?`); the program writes the full title into the finished profile (`profile::set_description`). The
  person's own earlier profile is never overwritten and is put back by undo.
- The extras (`src/app/extras.rs`, numbers in `data/{observers,references,validation,uniformity,finetune,reminders,matching}.toml`):
  saved references (kit's in `references.toml`, the person's in `Displays/References/`), observer (`-Q`, CCSS only,
  never compared across observers), PASS or FAIL (tone judged against the target's own curve in L*, never one gamma),
  evenness grid, by-eye fine-tune (stored per observer + correction + pair in `Displays/<Name>/Targets.json`),
  history and reminders (`Displays/<Name>/History.json`, read when the kit opens, no service), colorimeter self-check.
  Each is one optional step in `data/flow.toml`, gated by a `when` condition.
- The comfort extras (`src/app/comfort.rs`, `data/{ambient,gamut,setup-check,apple,daynight,compare,batch}.toml`): room
  light with the diffuser (`spotread -a`, only a colorimeter on the allow-list, only a reading with a lux figure counts),
  batch mode (`prepare` and `skip_in_batch` in `flow.toml`; the loops start and advance by themselves), "Check my setup"
  (`dispwin -d N -V -L` read-back, `-V` is fixed in `setup_check::verify_args`), day and night profiles (`ProfileWriter`
  keys `profile_switch` and `curves`), before and after (`compare::Preview`, a logged temporary change always put back),
  the gamut chart in the report (u'v', CIE 1931 only), Mac pre-checks and Apple's Fine-Tune numbers. On the Apple
  Silicon chips of `setup-check.toml` `no_op_bug` a "loaded" read-back is no proof.
- The HDR and 3D LUT extras (`src/app/output.rs`, `data/{hdr,lut}.toml`): `lut` runs Argyll's `collink` (all choices and
  flags in `lut.toml`, checked with `fakeread -p`); `hdr` shows PQ patches in the program's own window
  (`hdr_window.rs`, never opened outside a measurement or `hdr-window`) and reads them with `spotread`; the Windows HDR
  profile (`mhc2.rs`) is installed only through the engine key `hdr_profile`, extended list only. With HDR on, no monitor
  writer is handed out. Smoke runs: `lut`, `lut-options`, `hdr-info`, `hdr-plan`, `hdr-analyse`, `hdr-profile` (writes
  one new file, installs nothing), `hdr-window` (a small dim window for a moment).
- Television mode (`src/tv/`, `src/app/tvmode.rs`, `data/{tv,patterns}.toml`, goal "Set up a television" in `flow.toml`): the
  patch is a window of 10% of the screen area on black (`dispread -P`, scale in `patterns.toml`), the pattern pack is
  PNG stills and a Rec. 709 video (ffmpeg, colour decoded back and checked), the live meter turns a reading into arrows
  per grey step, and library `[tv]` notes become the guidance. Network control (LG ssap, Sony REST and ADB, Samsung
  IP Control) is built behind the one `tv::link::Link`: every request passes the guard (fixed deny list per brand, the
  brand's own list in `tv.toml`, default no) and goes to a transport; **this build can only make the dry-run transport**
  (`Live` exists, nothing builds it). TV settings go through the engine as classes `tv_api` and `key_press`
  (`TvWriter`, `KeyWriter`). `tv-plan` runs a whole session against a model TV; `tv-guard` shows what is refused. Never
  connect to or send anything to a TV or any network device while testing.
- Easy main path: the welcome screen has `Calibrate` (the main path) and `Extras`. Every optional thing is one row of
  `data/extras.toml` (scope `start` = the Extras screen, scope `screen` = the card on a finished screen), drawn by
  `src/app/extras_screen.rs`; add an extra there, not as a new button. A screenshot run starts nothing that reaches a
  device (`App::spawn` lets only `Detect` and `Instruments` through); all screens' pictures are in `docs/screens/`
  (`gui --shot <step> <png>`, add `--size 360x640` for the phone ones; set `MONITOR_CALIBRATOR_ARGYLL` to a prepared
  `tools/win/bin` so the welcome screen has no missing-tools box).
- The signal check (`src/signal.rs`, `data/signal.toml`, commands `signal-*`): a USB capture device reads a 16-step grey
  wedge through ffmpeg, in the device's own format, and the verdict is video range, full range, mixed or not the wedge,
  with crushed blacks and clipped whites told apart. `signal-devices` only lists; `signal-capture NAME` is the only
  command that opens a device, so test with `signal-analyse --synthetic` or `--raw` on frames made by ffmpeg.
  `prepare-stick` pins ffmpeg for Windows (`[ffmpeg]` in `data/tools.toml`) and writes `Signal check/`.
- The calibrate, verify, install, brightness and white jobs have never been run against a real monitor (by instruction
  on the owner's PC): the first run on a monitor with the colorimeter is their test.
