# Changes made on the stick on another PC, 1 December 2026

**Status at the end of the evening: read section 6 first.** Sections 1 to 5 were written before the source was
available and are kept as the record of what was found. Later the source was cloned from
`esruv/monitor-calibrator`, several of the problems were fixed on branch `fix/first-run-three-screens`, and the
stick now carries a program built from that branch. None of the fixes has been through a real measuring run yet.

Read this before rebuilding the stick. `prepare-stick` copies `data/` from the build PC, so the data changes below
are lost unless they are copied back into the project's `data/` folder first.

This session ran on a different PC and a different Claude account from the one the project is built on. It had the
stick only: the two programs, `data/`, `tools/` and `Displays/`. It had no source code (`src/`), so nothing in the
program itself was changed. Most of what the owner reported is in the program and is still open (sections 3 and 4).

## 1. The computer it was run on

- Windows 11 Pro, three screens, colorimeter X-Rite i1 Display Pro (Argyll sees it as `hid:/51`).
- Screen 1 (main): Samsung Odyssey OLED G9, EDID name "Odyssey G93SC", `SAM 749C`, serial HNTW800014, 5120x1440 at
  0,0, 240 Hz, Windows scaling 100 %, **HDR on**.
- Screens 2 and 3: two KTC H24T27, `SKG 2410`, both with serial 1, 2560x1440 at 100 Hz, placed above the Samsung at
  9,-1445 and 2569,-1440. Windows scaling is 125 % on both (Argyll and dxva2 report them as 2048x1152).
- Program: `monitor-calibrator 0.1.0`, the stick's build of 1 Dec 19:50.

## 2. What was changed (data only)

| File | Change |
|---|---|
| `data/library/models/ktc/h24t27.toml` | New. KTC H24T27 with `edid = SKG 0x2410`, facts read from the two units. |
| `data/library/panels/generic-ips-wide-24-qhd-100.toml` | New. Its panel: family `PFS_Phosphor`, chosen from the EDID primaries (R 0.669,0.314 G 0.284,0.646 B 0.151,0.054) by the README rule. No `ccss_files`. |
| `data/library/models/samsung/odyssey-oled-g9-g95sc.toml` | Added `edid = SAM 0x749C` (was "not found"). Replaced the "UNVERIFIED" `ddc` line with the capability string and the values read. |
| `data/monitors/samsung-odyssey-oled-g9-g95sc.toml` | New kit file: `ddc_allowed = [0x10, 0x12, 0x14, 0x16, 0x18, 0x1A]`, `ddc_verified = [0x10]`, `gain_nominal = 50`, the sRGB and OLED-care menu steps, the two traps. |

Checked afterwards with the program's own commands:

- `library`: 142 screen models, 96 panels, `problems: 0`. Both H24T27 now match `ktc/h24t27` (before: "no library
  match"), correction `pfs-ips-Samsung-G70D.ccss` (the family fallback).
- `detect`: all three screens have a library line. The Samsung was already matched before the change (by name).
- `flow-check`: every step has its words.
- `ddc-write --display 1 72 3`: "refused: the monitor's data file does not allow code 0x72", so the new kit file is
  being read.

Not checked: whether the window behaves differently with these files. Nobody has run a calibration since.

Also left on the stick by the tests: `Displays/H24T27/` (new folder, one backup), four
`... before ddc write*.json` backups and a `change log.json` under `Displays/Samsung Odyssey OLED G9 G95SC/Backups/`.
The only real writes were Samsung brightness 28 -> 27 -> 28; it is back at 28.

## 3. The reported problems and where each stands

### a. "It cannot detect this model" - fixed in data for the H24T27

`detect` said "library: no match for this model; the panel type is asked for" for both H24T27. Fixed by the two new
library files. Which screen the owner meant was not confirmed; the Samsung was matched all along.

Open, needs code: both H24T27 report serial 1, so both get the id `SKG-2410-00000001`. `persist` says a screen is
"found by this, never by display number", so the two cannot be told apart: one `Displays/H24T27` folder, one name,
one change log for both. `names.json` shows a longer key with the connector path for the MSI
(`MSI-3CF4-01010101@5&31a2e5a7&0&UID4357`), so some path already adds it; it is not added here. This matters for
the owner's plan in section 4: the two H24T27 will each need their own gains.

### b. "It does not set anything automatically / DDC does not work on the Odyssey" - open, in the window's code

DDC is fine on this monitor and through the kit's own engine:

- Capability string: `(prot(monitor)type(lcd)model(FALCON)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 08 0B 0C) 16 18 1A 52 60(01 03 04 11 12 0F 10) 62 8D FF)mswhql(1)mccs_ver(2.0)asset_eep(32)mpu_ver(01))`
- `ddc-read --display 1`: 0x10 = 28 of 50, 0x12 = 50 of 50, 0x14 = 1 of 5, 0x16/0x18/0x1A = 50 of 100, 0x72 no answer.
- `ddc-write --display 1 10 27 --apply` then `10 28 --apply`: written, read back, "The monitor was told to keep
  these settings", with HDR on. Each saved **7 settings** to the backup, six of them `monitor_ddc`.
- H24T27 (`ddc-read --display 2` and `3`): 0x10 = 75 of 100, 0x12 = 50 of 100, 0x14 = 2, gains 50 of 100,
  0x72 = 3 of 5. A same-value `ddc-write --apply` saved 7 settings and wrote nothing; a real write is untested.

But the two calibrations run from the window (20:52 and 21:09) saved only **3 settings** in
`... before calibration.json`: `os_profile`, `os_loader`, `os_refresh`. No `monitor_ddc` entry at all, and
`run.log` holds one line ("set up ...: 3 settings saved"). So the window's monitor_setup step never asked the
monitor for its DDC values, while the command line does on the same screen minutes later.

Guesses, not checked (no source here): HDR was on for this screen (`hdr_osd_note` says the program then changes
nothing on the monitor), or the window took the generic-monitor path because there was no `data/monitors/` file
then. The owner also said the monitor's USB-C service port is connected to the PC; that port plays no part, DDC
runs over the video cable and answers.

To tell the two guesses apart: run the window once more with the new kit file and HDR still on, then once with HDR
off, and look at the count in `run.log`.

### c. "Whenever I move the mouse it starts the test again" - open, in the program

Evidence in `Displays/Samsung Odyssey OLED G9 G95SC/Work/`:

- `2026-12-01 20.50/`: 25 `read-white-*.ti1` files between 20:56 and 21:07, started about every 20 s. Seven of
  the reads on the stick have a `.ti1` and no `.ti3` (started, never finished): 210114675, 210315640, 210430508,
  210439748, 210725955, and in `21.09/` 211339917 and 211406052.
- `pipeline.toml` allows `brightness_rounds = 6` and `white_rounds = 5`; this run did far more white reads than
  that, so the step was being started again rather than finishing.
- The words exist for it: `meas_retake = "Something came over the patch, so that part is being measured again."`
  and `measure_body = "Do not move the colorimeter or the mouse."`

So the retake check fires on mouse movement. Whether it fires for a pointer anywhere, or only when the program
thinks the pointer is inside the keep-out box, was not established. The mixed scaling in section 1 (100 % and
125 %, screens at negative coordinates) is the first thing to look at: a pointer position compared in the wrong
units would look like it is over the patch when it is on another screen. `run.log` records none of this; it
should log every retake with the pointer position and the box it was compared with.

### d. "The other screens do not go dark", e. "No progress bar or window to continue; it is hidden behind the black box", f. "Some boxes overlap" - open, in the program

As reported by the owner on this three-screen layout; not reproduced here (no measuring run was started in this
session, and `gui --shot <step> <png>` wrote no PNG when tried for `screens`, `monitor_setup` and `brightness`,
exit code 0, no message). For f the owner did not say which screen of the wizard; ask, or look at every step at
100 % and 125 % scaling.

What the data says should happen: `measuring.toml` `[surround]` covers every other screen, and `en.toml` describes
"the window on another screen, and the cover on the measured one". What happened is the reverse: the H24T27 screens
stayed lit, and the window with the progress line and Continue sat under the black cover.

Same suspect as c: cover windows and the control window placed from coordinates in the wrong units on a
mixed-scaling desktop with screens above the main one (negative y), plus window order (the cover is on top of the
control window). `src/cover_window.rs` and `src/app/measuring.rs` are the places. `run.log` should record, for
every cover and for the control window, the screen it was meant for and the rectangle it was given.

## 4. What the owner asked for during the session (new work, needs code)

1. **Learn an unknown model and keep it.** When a screen has no match, the program should gather what it can by
   itself (EDID ids, name, size, primaries, the DDC capability string and current values, the panel family by the
   README rule), write it to the stick as a model and panel file, and use it from then on, so an unknown screen
   never stops the run and is known the next time it is plugged in. Section 2 is that done by hand for the H24T27;
   the two new files show what the program would need to write. Today the program only asks for the panel type
   (`setup_kind_title`) and keeps a name in `Displays/names.json`.
2. **The plan for this PC:** calibrate the Samsung first, then set the two H24T27 to match the Samsung's target
   (the `match` goal: `ref_pick`, `ref_measure`, then each screen). It must run cleanly here, which needs b to e
   fixed and the shared id of the two H24T27 (3a) sorted out, since each will get its own brightness and gains.
   Note the Samsung's brightness reads 0..50 and the H24T27's 0..100, and the gains sit at 50 of 100 on both.

3. **Turn HDR off by itself.** The owner turned HDR off by hand on all three screens after the runs above, and wants
   the program to do it: switch HDR off before measuring and put it back afterwards, through the safe-change engine
   like any other setting (saved first, shown on the Changes card, undone by Undo). Today it only warns
   (`warn_hdr_on`, `warn_hdr_row`) and offers "Open display settings".
4. **Allow HDR calibration.** The owner wants to calibrate with HDR on, not only SDR. What exists today is the
   optional `hdr` step after a screen is done (measures peak, PQ tracking and clip point, and can make a Windows HDR
   profile: `hdr-info`, `hdr-plan`, `hdr-analyse`, `hdr-profile`), and it tells the person to turn HDR on by hand
   (`hdr_off_body`: "The program does not turn it on for you"). Wanted: HDR as a goal on the main path, with the
   program switching HDR on for it and off again for the SDR part.

**HDR state on the Samsung (two more bugs).** The owner says HDR has been off on every screen since the program first
asked, switched off by hand because the "Open display settings" button did nothing (`btn_open_display_settings`:
bug, open). `detect` and `hdr-info` still say "HDR supported true, on true" for the Samsung. Asked Windows directly
(`DisplayConfigGetDeviceInfo`), same moment:

- old query, type 9: `advancedColorSupported=1 advancedColorEnabled=1 wideColorEnforced=1`, 10 bits per channel
- new query, type 15: `hdrSupported=1 hdrUserEnabled=1 wideColorSupported=1 wideColorUserEnabled=0 activeColorMode=WCG`
- both H24T27: `advancedColorEnabled=0`, `hdrUserEnabled=0`, `activeColorMode=SDR`, 8 bits

So the Samsung is not showing HDR; it is in Windows' wide-colour mode ("advanced colour" on, enforced), and Windows
still holds the HDR switch as user-enabled. The program calls that "HDR is on", which looks like it reads
`advancedColorEnabled` from the old query. It should use the type 15 query and tell the three cases apart (SDR,
wide colour, HDR), because the person cannot clear a warning for a switch that looks off to them. Wide-colour mode
still matters for calibration (Windows manages the colours itself there), so it needs its own words and its own
handling. Why Windows holds `hdrUserEnabled=1` while the owner sees it off was not settled.

The owner wants an HDR on/off switch in the program itself instead of the button to Windows settings.

Open question for 3b stays: once the Samsung reads SDR, a run from the window shows whether "3 settings saved"
was caused by this state.

## 5. For whoever picks this up on the build PC

1. Copy the four data files in section 2 into the project's `data/` before the next `prepare-stick`.
2. Fix 3b to 3f in the source; they cannot be fixed from the stick. Then build section 4.
3. Make `run.log` say more. It was one line per run here, which is why c to f rest on file timestamps and the
   owner's description.
4. A test rig that matches this PC: one wide screen at 100 % as main, two identical screens at 125 % placed above it.

## 6. Later the same evening: fixes in the source

The owner gave the repository (`esruv/monitor-calibrator`). It was cloned to `D:\monitor-calibrator` on this PC at
`5f47607` (main, "Physical colour palette", #10), which matches the stick's build. Rust 1.99.1 (rustup) and the
Visual Studio 2022 C++ build tools were installed on this PC with winget to build it. Work is on the branch
`fix/first-run-three-screens`.

### What the source showed (root causes)

- **3b, no DDC in the window:** `jobs.rs` and `writers.rs` hand out no monitor writer while `hdr::hdr_on_now` is
  true, and `display/win.rs` took "on" from `advancedColorEnabled` of the old query. On this PC that bit is set
  because Windows drives the Samsung in its wide-colour SDR mode. So every monitor change was refused and the
  backup held only the three Windows settings. Not the missing data file.
- **3c, "starts again when the mouse moves":** the live reading of the brightness and white steps (`App::poll`)
  starts the next `dispread` only when a frame is drawn after `read_pause_ms`, and nothing asked for that frame.
  The window only drew again on input, so each reading waited for the mouse. The white reads in `Work/` are that
  loop, not retakes; the measure step was never reached in the two runs.
- **3d and 3e, window hidden behind the black box:** `overlay_circle` (hang step) and the colour tool's own black
  fill (`-F`) cover the whole measured screen, and outside the measure and verify steps nothing moved the
  program's window off that screen. With the Samsung as the main screen the window sat under them. Black covers on
  the other screens exist only in the measure and verify steps (`Stage`), which were not reached.
- **3a, shared id:** the H24T27 serial is the number 1, shown as `00000001`, which `placeholder_serials` did not list.
- **"Open display settings" did nothing:** `cmd /c start "" ms-settings:...` with no console. Not investigated
  further; replaced.

### What was changed

| Where | Change |
|---|---|
| `src/display/win.rs`, `src/display/mod.rs`, `src/display/mac.rs` | HDR state from `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2` (type 15, struct declared by hand because `windows` 0.101 lacks it): "on" only when the active mode is HDR; new `HdrState::wide_colour`; old query as the fallback. New `display::set_hdr` (`DISPLAYCONFIG_SET_HDR_STATE`, type 16, falling back to `SET_ADVANCED_COLOR_STATE`). |
| `src/main.rs` | `detect` prints "off (supported; Windows drives this screen in its wide-colour mode)". |
| `src/app/screens.rs`, `src/app/output.rs`, `data/ui/en.toml` | Screens step: "Turn HDR off" button on Windows instead of the link to settings. HDR step: "Turn HDR on" button. New `App::switch_hdr`. New words `btn_hdr_off`, `btn_hdr_on`, `hdr_switch_failed`; `hdr_off_body` and `warn_hdr_on` reworded. |
| `src/app/mod.rs` (`poll`) | Asks for the next frame when the pause before the next live reading is not over. |
| `src/stage_os.rs`, `src/app/measuring.rs`, `src/app/mod.rs` (`on_enter`) | New `stage_os::own_window_off` and `App::window_off_measured`: on every per-screen step, with two or more screens, the program's window is moved off the screen being worked on (to the main screen when that is free). |
| `src/stage_os.rs` (`front_and_at`), `src/app/measuring.rs` (`disturbed_now`) | A front window that does not reach the measured screen no longer counts as a disturbance, so using another screen during a run does not cancel it. A window over the patch still does. |
| `src/app/comfort.rs` (`batch_enter`) | The brightness and white loops start by themselves on entering the step outside batch mode too (the Changes card still asks). Brightness does not start again on the way back through a step that already ran. |
| `src/sys.rs` (`open_settings`) | Windows settings pages open through `explorer.exe`. |
| `data/naming.toml` | `placeholder_serials` gains `00000001`. |
| `data/` | The four data files of section 2. |

### What was checked, and what was not

Checked: `cargo fmt`, `cargo clippy --locked --all-targets -- -D warnings` clean, `cargo test` (there are no
tests), release build. With the new program on this PC: `detect` reads the Samsung as HDR off; `hdr-info` "on
false" for all three; `persist` gives the two H24T27 separate keys
(`SKG-2410-00000001@5&2b4a3d62&0&UID4353` and `...UID4358`, named "KTC H24T27" and "KTC H24T27 2");
`library` problems 0; `flow-check` passes.

**Not checked: anything in the window.** No measuring run, no click through the steps. The window move, the live
reading without the mouse, the HDR buttons, the auto-start of the loops and the settings link are untested.
`gui --shot <step> <png>` writes no picture on this PC (runs about 16 s, exit 0, no file; same with the old
build), so the screens could not be looked at that way either. Not looked into.

### Known gaps and rule breaks to review

- `switch_hdr` changes a Windows setting directly, not through the safe-change engine: no snapshot, no Changes
  card, no log row, no undo. CLAUDE.md asks for the engine. It also sleeps 1.5 s on the window's thread.
- The program does not switch HDR off by itself before measuring and back afterwards; it is one button.
- Wide-colour mode is only reported. Whether Windows' own colour management in that mode spoils an SDR
  calibration or the profile install was not looked at, and why Windows holds `hdrUserEnabled=1` there is open.
- `00000001` in `placeholder_serials` is a patch for this model. The general fix is to add the connection to the
  key whenever two connected screens share an id.
- `names.json` on the stick still holds the old shared key `SKG-2410-00000001` ("H24T27") and there is a
  `Displays/H24T27/` folder from the earlier test; the new keys will get "KTC H24T27" and "KTC H24T27 2".
- Other screens still stay lit during the hang, brightness and white steps (covers only in measure and verify).
- Section 4's requests are not built: learning an unknown model and saving it, HDR as a main calibration goal.
- 3f (overlapping boxes) was not found; the owner did not say where.

### On the stick now

- `monitor-calibrator.exe`: built from the branch on this PC (17,621,504 bytes).
- `monitor-calibrator (before 1 Dec fixes).exe`: the build the stick came with.
- `data/naming.toml` and `data/ui/en.toml` from the branch, plus the files of section 2.
- The Mac and Linux programs on the stick are still the old build.

## 7. During the owner's first real run (Samsung, about 21:47 to 22:10)

The build of section 6 ran on the Samsung with the colorimeter. What the stick's files show of that run
(`Displays/Samsung Odyssey OLED G9 G95SC/Work/2026-12-01 21.47/` and `Backups/change log.json`), read while it ran:

- **DDC works in the window now.** The set-up saved 10 settings (3 before). The white loop wrote red gain 50 -> 46
  and blue gain 50 -> 23, then 16, then 12 over three presses of "Set it for me", each followed by the save command.
- **The white loop under-corrects on this monitor.** White started at x 0.2892, y 0.2852 (goal 0.3127, 0.3290). Each
  round closed about a fifth of what was left: after 5 rounds 0.3005, 0.3066; after 20 rounds 0.3076, 0.3214, with
  blue at 12 of 100. `white_gain_exponent = 2.0` is far too strong for these gains. The loop ran out of its 5 rounds
  and the window said "As close as this screen allows", which was not true.
- **The gains change the brightness.** White luminance in the readings went from 122 to 160 cd/m2 while blue came
  down (absolute Z stayed near 183, X and Y rose): this monitor seems to rescale rather than cut. The brightness
  step had already finished, so the calibration would have run about 30 % brighter than the goal.
- The owner's remarks from the run: the spinner is too big and says nothing about time, the bar does not move, the
  other screens stay lit and the wallpaper shows around the window, the "match to one I trust" wording names Apple
  devices and a phone, the trusted screen should be calibrated first when it is not, and there should be an
  automatic mode to walk away from.

`run.log` still holds one line for all of this. It needs the rounds, gains and readings of each loop.

### Changed in the second commit (built, not yet run in the window)

| Where | Change |
|---|---|
| `src/solve.rs`, `src/jobs.rs` (`set_white`), `data/pipeline.toml` | The white loop learns each gain's strength from what the last move did (`solve::learned_exponent`, exponent kept inside 0.15 to 4) and uses it for the next move; `white_solve_with` takes one exponent per channel and `WhiteSolve` reports `scale`. Up to 10 rounds (was 5); it ends early when two rounds in a row are no closer than the best. Three unit tests, the first in the project. |
| `src/app/mod.rs` (`on_done`) | When the white loop ends with the brightness outside the band, the brightness step runs once more for that screen (`rebrightened`, once per screen), with a line saying why. |
| `src/app/measuring.rs`, `src/app/mod.rs` | In the per-screen steps that read the colorimeter (`READING_STEPS`: hang, meter_check, dimming_check, brightness, white, quick_check) the window is maximised and dark on its own screen and every further screen gets a black cover (`dark_covers`, dropped in `go`). |
| `src/app/screens.rs` | `busy_line`: a 14-point spinner, the words, and "About N min left" with a moving bar when the length is known (the before check) or the time so far (brightness, white with its round number). |
| `src/app/mod.rs`, `src/app/screens.rs` | Match goal: a connected trusted screen the kit has not calibrated (`ref_needs_calibrating`: no profile this visit, not installed, empty history) gets "Calibrate it first" (`Act::CalibrateRefFirst`: accurate goal, that screen only), and the finish screen then offers "Match the others to it" (`Act::MatchOthers`: ticks back, match goal, straight to `ref_measure`). |
| `src/app/changes_ui.rs`, `data/batch.toml`, words | Automatic mode: the batch row is offered from one screen and called "Automatic"; while it is on, a job's Changes card is confirmed at once (`on_card`). |
| `data/ui/en.toml`, `data/reference-kinds.toml` | No device examples in the goal words; the "iPad or iPhone" kind is gone; `white_close` says the controls stopped bringing it closer; `measure_body` no longer tells people not to move the mouse. |

### To review on the build PC

- **Automatic mode confirms every card by itself and is ticked by default** (`default_on = true`, `min_screens = 1`).
  That is what the owner asked for ("go idle"), and it is against CLAUDE.md's one card per change. The engine still
  snapshots, reads back and logs. Decide whether it should be off by default or get one card at the start.
- The "calibrate first" path is two passes glued together by two buttons, not one flow; the finish screen of the
  first pass writes its report as usual.
- `gain_nominal = 50` in the Samsung kit file is the ceiling the white loop gives each gain. Blue ran down to 12
  with the white still short of the goal; if the learned exponent does not get there either, the ceiling is the
  next thing to look at (the monitor accepts up to 100).
- The black covers of the reading steps take the third screen away from the person for those steps.
- None of this has been through the window yet.

## 8. Third commit (about 22:20): overlapping rows, one screen at a time in automatic mode

- **3f found:** the owner's screenshot of the screens step showed the Automatic row's three-line description running
  into the "Show numbers" button. `theme::row_height` gave every choice and tick row with a description a fixed 68
  points. It now measures the wrapped description, and the mark sits level with the first lines on a tall row
  (`row_mark_y`). This applies to every `choice_row` and `tick_row`, so other long descriptions are fixed too.
- **Automatic mode finishes one screen before the next** (`flow.rs`): the set-up of every screen is no longer done
  first. `prepare` in `flow.toml` is now unused. After a screen is done the program waits on the next screen's
  hang step until the colorimeter is moved and the button pressed.
- **Automatic mode carries on after a brightness or white loop that stopped short of its goal** (`batch_done`), so
  a screen is finished with nobody in the room.

Built, linted, tests pass, `flow-check` passes. Not yet run in the window when this was written.

## 9. Fourth commit (about 22:35): the cover went over the app's own screen; the taskbar on the measured screen

The owner's second run reached the measure step in automatic mode. After the colorimeter was lined up the program's
window could not be seen, and the taskbar still showed on the Samsung.

- **Cause of the hidden window:** two pieces of code each guessed which screen the window was on. The reading steps
  had moved and maximised it on one screen (the last of the two H24T27); the measuring run (`Stage`) assumed the
  first other screen, tried to move the maximised window there through the window library (which did nothing), and
  put its black cover over the screen the window was really on. Now `App::window_screen` asks the system where the
  window is (`stage_os::own_window_centre`), the run uses that screen as its page (`page_on`), and a move is done by
  the system itself (`stage_os::own_window_off` with `from = None`), not through `ViewportCommand::OuterPosition`.
- **Taskbar on the measured screen:** in the reading steps the measured screen had no cover of the kit's, only the
  colour tool's own black fill, which the taskbar sits above. `App::cover_measured` now puts the topmost black
  cover with a hole for the patch on it, in the reading steps and from the moment the hang step's reading starts.
- **Not done, and why:** the owner expected the main display to be switched so notification pop-ups cannot land on
  the measured screen. Nothing changes the Windows main display. It is a system-wide change (icons, the taskbar and
  every program's windows move) and was never built. Pop-ups appear at a corner of the main screen, the patch is in
  the middle, so they do not cover it; they do add light at the edge of an OLED. If wanted, the safe way is Windows'
  "Do not disturb", through the safe-change engine.

Built, linted, tests pass. The app was reopened with this build; no measuring run had been made with it when this
was written.
