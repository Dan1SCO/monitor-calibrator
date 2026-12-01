# monitor-calibrator: architecture

One Rust crate (library plus thin `main.rs`), platform code behind `cfg(windows)` and `cfg(target_os = "macos")`.
Screens are in `ui-flow.md`. UI words live in `data/ui/en.toml`.

## Decisions

| Area | Decision |
|---|---|
| GUI | `egui`/`eframe` (glow, accesskit), one exe or .app, no WebView, plain wizard. The system's own font with hinting and the type scale come from `data/ui/look.toml`; the Windows exe carries a per-monitor DPI v2 manifest, an icon and version info (`build.rs`, `assets/`). |
| Report | `verdict::build` turns a before and an after `Analysis` (every patch kept) and the aim into one `Page`: stats with before, after, an honest verdict and a picture, "What we did" from the change log, "What calibration cannot fix", a 0 to 100 score from the average delta E 2000 (checked against Argyll's `colverify` to 1e-6, `examples/de2000_check.rs`). The HTML report (`report.rs`) and the finish screen draw the same page; words, limits, score and colours are `data/report.toml`. The before is read on the hang step on the verification's patches, the screen as found. |
| EDID | Windows: registry `Enum\DISPLAY\<hw>\<instance>\Device Parameters\EDID`, found from the DisplayConfig target's device path. macOS: `ioreg -k IODisplayEDID` matched to the CoreGraphics display by vendor and product; Apple Silicon lists no EDID, so the vendor, product and serial from CoreGraphics (and the name from `system_profiler`) stand in, and the monitor data files match on those. Own parser (`edid.rs`). |
| DDC Windows | dxva2 (`ddc/win.rs`), same calls as `reference/ddc.ps1`. |
| DDC macOS | Stage 2: Intel IOI2C, Apple Silicon private IOAVService (as m1ddc). Guided on-screen-menu steps are the fallback, so DDC is never required. Built-in screens: brightness by hand. |
| Safe changes | One engine for every device writer (`changes.rs`, writers in `writers.rs`, rules `data/safe-change.toml`): snapshot of every readable setting, plan (each change checked against its device class's allow-list, a monitor's own capability list, and a fresh read of the value it replaces), one Changes card, apply one at a time (log row first, write, read back, log result; a mismatch stops and offers a put-back), log. A measure-and-adjust loop is one card row set "by measuring" within a range; each step is still checked and read back. The card is not a formality: `Plan::confirm` needs the `CardShown` proof that only `Card::confirmed()` makes, bound to the plan's rows (device, setting, before, after); a job shows its card through `jobs::Gate` (the window's modal, or the command line's printed card), builds the plan again after the answer and shows a new card if anything moved. Undo asks for `undo::Deliberate`, the sheet's button held for `confirm_hold_ms`; it is limited to one screen and one visit (`Scope::Visit`, linked rows only from the same screen and visit), and "Redo" needs a card too. The loader pause and the before/after toggle write their log row first and refuse to change anything without it. Classes: monitor DDC, OS profile, OS loader, OS refresh; TV API and key press go through the same engine (`TvWriter`, `KeyWriter`) against the dry-run link only. |
| DDC safety | `Ddc::write_checked` is the only raw write and `Ddc::save_checked` the only raw "Save Current Settings" (MCCS command 0x0C: Windows `SaveCurrentSettings`, macOS the raw DDC/CI message over the IOAVService path); only `writers::DdcWriter` calls either. Standard codes 0x10 0x12 0x14 0x16 0x18 0x1A 0x72, only if the monitor's capability string lists them (and its data file allows them), read-back after each write. The save is sent only when `cmds(...)` lists 0C, and the standard's 200 ms wait follows it (`[save] settle_ms`). Never-write list, fixed in the program (the data file can only add): 0x04 0x05 0x08 0x60 0xCA 0xCC 0xD6 and everything from 0xE0 up. |
| Make it stick | A setting that the monitor forgets at power-off is not done. The engine's last step, `Applier::finish`, sends the save (writer key `ddc_save`, allowed in `safe-change.toml`, logged as its own `action_only` row, never on a card, nothing to put back) after the kit's monitor changes, a put-back or a redo, and reads every written value back (`Kept`). Which strategy a monitor needs is data (`data/persist.toml`, `[persist]` in a model, panel or monitor file, `Displays/persist.json` learned by the power test). Details in "Make it stick" below. |
| Undo | Built on the change log (`undo.rs`). "Undo all" is not a primary button: it opens a sheet listing exactly what goes back (newest first, linked changes together, the sheet says so) and the confirm is held for `undo.confirm_hold_ms`. Each row has its own "Put back"; a put-back row stays, struck through, with "Redo". "Something looks wrong?" lists the latest changes with a before/after preview that goes through the same engine. A visit that ended mid-change (a log row still Pending, or applied in a visit never completed, or a loader pause never switched back) is offered at start-up. |
| Naming | `naming.rs` and `data/naming.toml`: friendly screen name from the library (renamable once, stored by EDID and serial), profile title `<Name> · <Target> · <D Mon YYYY>`, profile file `<Name> · <Target> · <YYYY-MM-DD>.icm` (" 2" when taken), backups `<YYYY-MM-DD HH.MM> before <action>.json`, reports `<YYYY-MM-DD> <Target>.html`. No ids or hashes are shown. Only characters both Windows and macOS accept. |
| Measuring | ArgyllCMS child processes (`dispcal`, `dispread`, `iccvcgt`, `dispwin`), `ARGYLL_NOT_INTERACTIVE=1`, newlines on stdin, output streamed. |
| Argyll bundling | `prepare-stick` downloads the pinned builds listed in `data/tools.toml` (Windows x64, macOS arm64 native, macOS x64), checks SHA-256, unpacks `bin/` and `ref/` into `tools/<platform>/`, writes `tools/ARGYLL-NOTICE.txt` (AGPL notice and source URL). |
| Monitor library | `data/library/` (README there): `models/<brand>/<model>.toml` (EDID vendor and product, OSD paths, what to switch off) -> `panels/<panel>.toml` (tech, correction files, traps) -> `ccss/`. A screen is matched by EDID code (sister models that share one are told apart by how well the EDID name fits), else by a model code in its name, else (a built-in screen) by the computer's own model name and chip (`rules.toml`); otherwise the person picks the panel type, with a wide-gamut LCD pre-selected from its EDID primaries. `rules.toml` maps the library's families to the kit's panel types and derives the trap flags; `picks.toml` holds the research's correction pick per model. Televisions are in the library for later and are never matched to a computer screen. |
| CCSS | Order: the kit's own `data/monitors/<model>.toml` `ccss`, the research pick for the model (`picks.toml`), the model's panel files, the panel type (`data/ccss/panel-types.toml`), else a visible warning. Files are looked up in `data/ccss/` then `data/library/ccss/`. |
| Profile install | Windows: `dispwin -I` per user, calibration loader on. macOS: `~/Library/ColorSync/Profiles` plus `ColorSyncDeviceSetCustomProfiles` (stage 2), `dispwin -I` as fallback. No admin; if a step needs one the UI says so. |
| Data | TOML read by generic code: `data/monitors/*.toml`, `targets.toml`, `known-models.toml` (entries without a source are dropped), `ui/en.toml`. |
| Toolchain | `rust-toolchain.toml` pins 1.99.1 with the Windows and both macOS targets. Dependencies pinned exactly. No crate with a C build script, so the Apple targets check from Windows. |

## Stick layout

```
monitor-calibrator.exe     Monitor Calibrator.app     OPEN-ON-MAC.txt   README.txt
tools/win  tools/mac-arm64  tools/mac-x64      Argyll bin/ and ref/, ARGYLL-NOTICE.txt; tools/win also ffmpeg.exe, FFMPEG-LICENSE.txt, FFMPEG-NOTICE.txt
data/       tools.toml targets.toml known-models.toml extras.toml signal.toml ui/en.toml monitors/ ccss/ library/ ...
Signal check/               Grey steps.png and Grey steps Rec709.mp4 (the signal check's picture, written by prepare-stick)
Displays/<Name>/Profiles/   <Name> · <Target> · <yyyy-mm-dd>.icm (older ones kept, the newest marked)
Displays/<Name>/Backups/    <yyyy-mm-dd HH.MM> before <action>.json, change log.json
Displays/<Name>/Reports/    <yyyy-mm-dd> <Target>.html
Displays/<Name>/Work/<yyyy-mm-dd HH.MM>/   run.log *.cal *.ti3 working profiles
Displays/Visits/<yyyy-mm-dd HH.MM>/        the visit's assessment.json and report, working files of an uncalibrated screen
Displays/names.json         the names people gave their screens
Displays/persist.json       what the power test learned per screen key (what was kept, "forgets"), a test waiting for its second half, the sign-in choice
```

The screen's internal key is the EDID vendor, product and serial (identical monitors with a placeholder serial get the
system instance id appended); it is stored in `names.json` and the change log and never shown. Folders carry the
friendly name; two identical screens get "<Name>" and "<Name> 2".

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

Tone when matching (owner's decision, 1 Dec 2026): when the goal is "make these screens look the same", the weaker
screen's tone curve is fitted so its mid-tones match the reference's (a power curve above its own black, output-offset
style), not BT.1886 per screen; BT.1886 on each screen's own black stays the choice when a screen is calibrated alone.
Evidence: the MSI QD-OLED (black 0) shows 50 % grey at 18.9 % of white, the ROG IPS on BT.1886 with its real black at
21.8 %, a 15 % mid-tone difference people see as "blue looks deeper on the MSI". The report names it ("Mid-tones matched
to the MSI; near-black cannot match"). Not built yet: the matching path still aims each screen at the target's curve.

## Accuracy extras

All numbers are TOML in `data/`; the code is `src/{observer,references,validate,uniformity,finetune,history,matching}.rs`
and the screens `src/app/extras.rs`. Each is one optional flow step, never on the main path.

- **Observer**: `observers.toml`. Argyll `-Q` is sent only with a CCSS correction; `2015_2` is experimental and
  refused without one, and its brightness is not photometric so brightness goals are not checked. Readings of
  different observers are never compared (`Observers::comparable`); the Apple 2026 matching function is listed
  but cannot be measured and is comparable with nothing else.
- **References**: numbers only (white xy, nits, curve kind, observer, correction), so a stick works on any computer.
  Kit ones in `references.toml`, saved ones in `Displays/References/<Name>.json`. A different correction costs a
  stated limit; a different observer blocks.
- **Honest limits** (`matching.toml`): brightness and range reach, a MacBook Air stays at 2.2, 2.4 on a Mac needs a
  MacBook Pro's custom mode and Fine-Tune Calibration, not a profile.
- **PASS or FAIL** (`validation.toml`): white du'v', brightness %, grey steps in L* against the target's own curve
  (BT.1886 from the measured black). The verdict bands use the same curve (`validate::gamma_error`).
- **Evenness** (`uniformity.toml`): 3x3 or 5x5, white and 50% grey at each point (`dispread -P ho,vo,size`),
  luminance % and du'v' against the centre, good under 10% and 0.004. The score feeds the best-screen ranking, from
  this visit or the screen's history.
- **Fine-tune** (`finetune.toml`): 90% white and 50% grey at matched luminance on both screens, a u'v' pad (box
  0.008, wider 0.012, step 0.0005, nothing under 0.002), a second viewer averaged. Gains route for small nudges
  (white loop, then read again and store), calibration route for larger ones.
- **History** (`History.json` per screen) holds checks, evenness, meter checks and fine-tunes; `reminders.toml`
  says what is due when the kit opens. **Self-check**: white read as the screen is, against the saved reference of
  its own model; a mismatch is worded "the colorimeter or the screen has changed".

## Comfort extras

Data in `data/{ambient,gamut,setup-check,apple,daynight,compare,batch}.toml`; code `src/{ambient,gamut,setup_check,apple,
daynight,compare}.rs`, screens `src/app/comfort.rs`, commands `src/comfort_cli.rs`.

- **Room light**: `spotread -a -O` on a colorimeter listed in `ambient.toml`; only a line with a lux figure counts (the
  tool falls back to a screen reading when the instrument has no ambient mode). Lux bands pick the target on the target
  screen, which then shows only the answer and a way to change it; a MacBook Air stays at the standard curve.
- **Batch mode**: with two or more screens ticked, steps marked `prepare` (monitor set-up) run for every screen first,
  then the colorimeter goes from screen to screen; the brightness and white loops start and advance by themselves,
  `skip_in_batch` drops each screen's "done" screen, and the person is asked only to move the colorimeter.
- **Check my setup**: per screen `dispwin -d N -V -L` (loaded, not loaded, no curves, unknown), refresh against the best,
  loader, the monitor's settings against what the kit last left (see "Make it stick"); on a Mac `pmset` and `defaults`
  checks and the chips whose curve loading is a known no-op. A fix is one engine change (`jobs::apply_fix`: refresh,
  `curves`, `profile_switch`, `PutSettingsBack`). Each screen is found again by its key when the job runs.
- **Day and night**: `Displays/<Name>/Profiles/Day and night.json` maps a slot to a profile file; a finished calibration
  fills the slot whose targets list it; the switch is a `profile_switch` change (default profile, then `dispwin -L`,
  read back with `-V -L`).
- **Before and after**: `dispwin -c` and `dispwin -L` over a picture drawn from `compare.toml`; a logged temporary change
  (`curves_preview`), put back when the step is left or the program ends.
- **Gamut chart**: u'v' with the CIE 1931 locus, sRGB, Display P3 and Rec. 2020 and the measured triangle; coverage is the
  clipped overlap over the standard's area, the size is the area ratio. Not drawn for another observer.
- **Apple Fine-Tune**: for a MacBook Pro or an XDR or Studio display on a Mac, the measured white x, y and luminance to
  type into System Settings.

## Make it stick

Settings must survive a restart on every brand and platform. Code `src/{persist,drift,power_test,persist_cli}.rs`,
screens `src/app/stick.rs`, data `data/persist.toml`, words in `data/ui/en.toml` (`persist_*`, `stick_*`, `power_*`,
`sign_in_*`).

- **Save after DDC writes** (`changes::Applier::finish`): after the kit changed or put back monitor settings, tell the
  monitor to keep them (`Ddc::save_checked`), then read every written value back. Not on a card: the card shows what the
  person decides, the save is how a change is finished. A job that adjusts by measuring (brightness, white) calls
  `finish()` when its loop ends; a plan with no row set by measuring is finished by `apply` itself. `Caps` gained `cmds`.
  The read-back after a save shows the monitor still answers with what was set; only the power test proves it survives.
- **Strategy per device** (`persist::resolve`): `ddc_save` (the save above), `auto` (the monitor keeps changes by itself),
  `osd_confirm` (a guided step: open the menu once and close it, or the brand's own user mode), `vendor_app` (a brand's own
  program such as MSI Gaming Intelligence may hold or override the settings: a note), `os_side` (what the computer holds:
  colour profile and loader and refresh rate on Windows, ColorSync on a Mac). Layers, later wins: `[generic]`, the brand
  entry (library brand name, else EDID vendor code, else a whole word in the screen's name), the panel's, the model's and
  `data/monitors/<model>.toml`'s `[persist]`, then what the power test learned. `ddc_save` becomes `fallback`
  (`osd_confirm`) when the monitor does not list 0C. Every entry cites its source; `guess = true` says nobody checked it.
- **Proof** (`power_test.rs`, the Power test extra): read every monitor setting, the calibration read-back
  (`dispwin -V -L`), refresh rate, loader and profile; keep that on disk (a restart does not lose it); after the monitor
  was switched off and on (the person says how) read again and call each setting kept or lost, "kept by the monitor" or
  "kept by this computer" (`Keeper`, also in snapshots and log rows). A monitor that lost settings after a save is marked
  `forgets` in `Displays/persist.json`; one that lost them with no save says to save and test again.
- **Menu-only settings by measuring** (`fingerprint.rs`, `data/fingerprint.toml`, brand-agnostic, nothing written to the
  screen): colour space from the measured red, green and blue against sRGB, P3 and the EDID's native primaries; automatic
  dimming from a black patch with a black and then a white surround (skipped on a self-emissive screen); tone, white
  point, peak white; a small white window against full field for brightness limiting; white under `min_white_nits` stops
  with "the colorimeter is not on this screen". API: `fingerprint::measure(unit, cfg, hints, cancel, emit) ->
  Fingerprint` (the job `Request::Fingerprint`, which asks the window for the white surround with `Event::Surround`),
  `Fingerprint::plain_lines(&Texts)` for (label, value, sentence), `diff(cfg, old, new, hints, texts) ->
  Vec<LostSetting>` with the menu path from the library (`Hints::of`). The reference fingerprint is kept per screen in
  `persist.json`. `persist::sweep` reads every monitor code 0x00 to 0xFF (reads only) in the power test; the start-up
  check reads only the codes that answered then and shows the ones that moved as a hint, not proof. The `transport`
  field of the data is `ddc`; a vendor path is not implemented.
- **Start-up and Check my setup** (`drift.rs`, `setup_check.rs`): screens are found by `Naming::screen_key`
  (`Naming::find`), never by the system's display number (`\\.\DISPLAYn` is handed out again after a restart). The
  window runs the check once when it opens: the calibration not loaded while its profile is still the screen's
  (`Fix::Curves`), a refresh rate below the best (`Fix::Refresh`), and monitor settings that differ from what the change
  log says the kit last left there (the newest change in effect per setting, never the snapshot taken before a change), as
  one Changes card (`Fix::PutSettingsBack`) followed by the save. A monitor known to forget says so.
- **Sign-in** (off by default): "Put my settings back when I sign in" is stored in `persist.json`; the check that runs
  from it is `startup-check --at-sign-in --apply` (only the monitor settings and the calibration, never a refresh rate;
  the printed card is confirmed by `--apply`). It works only while the kit is on the computer or stick at sign-in, and
  no sign-in entry is created yet (`TODO.md`).

## HDR and 3D LUT extras

Data in `data/{hdr,lut}.toml`; code `src/{hdr,hdr_window,mhc2,lut}.rs`, screens `src/app/output.rs`, commands
`src/{hdr_cli,output_cli}.rs`. Each is one optional step (`hdr`, `lut`) from the done screen.

- **3D LUT** (`lut.rs`): `collink` links Argyll's `ref/` sRGB or Rec. 709 profile to the screen's measured profile with the
  chosen curve (`-I B` BT.1886, `-I g:2.2`, `-I G:2.4`, none for the sRGB curve), range (`-e`/`-E`), size (`-r`, .cube
  only) and file type (`-3 c`, `-3 m`). The calibration curves are left to the OS (`loaded`) or put in the table (`-a`,
  `-H` for madVR). The check sends a grey ramp and the corner colours through the link and the profile with
  `fakeread -p` and compares them with the curve's own formula (BT.1886 from the screen's black) and the source
  primaries; it proves the maths against the profile, not the screen. The "LUT for PushFPS" preset is Rec. 709,
  BT.1886, video range in and full range out, 33 or 65 points. Files: `Displays/<Name>/Profiles/<Name> · LUT <input> <curve> <range> <size> ·
  <date>.cube|.3dlut`.
- **HDR measuring** (`hdr.rs`, `hdr_window.rs`): the program's own borderless window over the screen (Windows: Win32 window
  on its own thread with a Direct3D 11 flip-model swap chain, 10 bit, told it is Rec. 2020 PQ, `ClearView` fills the
  patch; macOS: a layer holding a 16 bit PQ image with extended range on, put up on the main thread) shows PQ signal
  patches; `spotread` reads each. Peak per window size (1, 2, 10, 25, 50, 100 %), PQ tracking on a 10 % window, the
  roll-off and clip points, black, white, primaries. The screen must already have HDR on; the kit never turns it on. With
  HDR on no monitor writer is handed out (many monitors lock their menu), so every monitor change is refused.
- **Windows HDR profile** (`mhc2.rs`): ICC v4 display profile with the `MHC2` tag in Microsoft's layout (min and peak
  luminance, identity matrix and curves, `lumi` full-frame, measured primaries and white). Metadata only: it changes no
  colour. Installed and associated through the engine key `hdr_profile` (`ProfileWriter`): the extended list only
  (`ColorProfileAddDisplayAssociation(..., associateAsAdvancedColor = true)`), and the read-back checks the SDR profile
  is unchanged. Put-back removes the association or restores the earlier extended profile; the file is kept.
- **Console helper**: numbers a console asks for from the readings (Xbox: lowest, peak, whole-screen); the PS5 is set by
  eye and gets the method and the readings to compare with.

## TV mode and small displays

Data `data/{tv,patterns}.toml`, `data/tv/` (LG manifest, the patch web app); code `src/tv/*`, `src/tv_cli.rs`, screens
`src/app/tvmode.rs`. The goal "Set up a television" has its own steps in `flow.toml` (`tv_setup`, `tv_patterns`,
`tv_meter`, `tv_control`, `tv_done`); the per-screen calibration steps are left out of it (`skip_goals`).

- **Patches**: from this computer (the TV is a screen: `dispread` draws a window of 10% of the area on black, `-P` scale
  from `patterns.toml`) or from a USB stick: PNG stills of every grey step any white-balance menu uses (2, 10, 20 point),
  the six colours, near-black and near-white bars, a ramp and 1-pixel chroma stripes, plus a Rec. 709 video made by ffmpeg
  from the same stills (matrix and range told outright, tagged BT.709 video range, one chapter per patch, the colour of a
  red patch decoded back and compared). The remote-stepping list is the same step list.
- **HDMI range and 4:4:4**: the range verdict reads full-range codes 0, 8, 16, 24, 32... (a video-range TV runs codes
  below 16 into black; a full-range TV with video-range input lifts black); 4:4:4 is the person's yes or no on a stripe
  pattern the program draws on the TV. The program never changes the graphics card's output.
- **Live white-balance meter** (`wb.rs`): each grey step's XYZ becomes linear Rec. 709 RGB; red and blue are judged against green
  (a neutral grey has all three equal, and a TV's menu leaves green alone), and each one's error in percent gives an arrow (turn up, turn down, leave) and a size (a little, some, a lot) from
  `[meter.bands]`; the brightness arrow compares the step with the target curve (BT.1886 from the TV's black). The reading
  is one `spotread` that stays open (`live.rs`) or `dispread` windows from the computer.
- **Guidance** (`guide.rs`): the library's `[tv]` section in plain words (links taken out into a "where this comes from"
  list, UNVERIFIED said as "not yet checked"), and which of the 2, 10, 20 point menus it names.
- **Network control** (`link.rs`, `writer.rs`, `session.rs`, `brands.rs`): one `Link` is the only place a request leaves. The
  guard has a fixed deny list per brand in the program (LG: service menu and its flag, TPC/GSR, hotel and installation menus,
  IP control, config writes, reboot, power; Samsung: the factory key, DDC reset, reboot; Sony: ADB `pm grant`, `settings put`,
  `pm uninstall`, any package but its own), then the brand's own list in `tv.toml` (a request not named there is refused),
  then rules: LG's alert calls only through the settings route, the calibration endpoint only for `PTN_` pattern commands.
  Transports: `DryRun` (a model TV in memory, answers in the brand's own shape) and `Live` (LG websocket on 3000 or 3001,
  Sony HTTP with the pre-shared key, Samsung HTTPS with a pinned certificate, ADB for the program's own app); this build
  has no path that makes a `Live`. Secrets (client key, pre-shared key, token) live in `TV access.json`, never in a log or
  backup; closing access blanks them and keeps the file.
- **Safe order** (`session::dry_session`): backup (raw replies and parsed values, saved, parsed again), plan, one Changes
  card, apply one at a time with a read-back, put back, cleanup (the program closes what it can; the rest are guided steps
  each with how to tell it is off). Samsung's white balance, gamma, Game mode and Input Signal Plus have no setter on a
  consumer set and stay guided; every LG calibration upload is outside the allow-list.
- **Small displays**: a screen under 11 inches that nothing else matches gets the library's generic small-screen model
  (`rules.toml` `[small_display]`) and a warning that the correction is a curve applied by this computer only.

## Easy main path, the Extras screen and the signal check

The main path is the welcome screen's `Calibrate` button: goal (already chosen: accurate), screens, then the steps of
`flow.toml`. Everything optional is one list, `data/extras.toml` (id, scope, label key, description key, condition name),
drawn by one generic piece of code (`src/app/extras_screen.rs`): scope `start` is the Extras screen (reached from the
welcome screen, outside the step list, no step count), scope `screen` is the card on a finished screen. A condition is a
name the program evaluates (`has_screens`, `has_report`, `can_compare`, `apple`, `hdr_possible`, `has_profile`). The
television goal is chosen from the Extras screen, and `skip_goals = ["tv"]` on the goal step leaves the goal screen out.
A screenshot run starts only the screen and colorimeter search (`App::spawn`): nothing that reaches a monitor, a profile,
a capture device or the loader.

The signal check (`src/signal.rs`, `src/signal_cli.rs`, `data/signal.toml`): a USB capture device (ffmpeg: dshow on
Windows, avfoundation on a Mac) reads one frame of a 16-step grey wedge, in the device's own uncompressed format
(yuyv422, uyvy422, nv12, then compressed mjpeg as a less certain fallback), and ffmpeg writes the frame without converting
it, so no range conversion hides what is measured. The brightness plane is read, the median of the middle of each bar is
taken, and the verdict is: video range (black near 16, white near 235), full range (0 and 255), mixed ends, or not the
wedge (flat, or steps going the wrong way); the darkest pair (codes 0 and 8) run together means crushed blacks, the lightest
pair (248 and 255) clipped whites. Every limit is in `signal.toml`. It reports what reaches the capture device, which may
have changed the range itself, and cannot tell HDR. The same wedge is a picture and a Rec. 709 video on the stick
(`Signal check/`) and a full-screen window on a chosen screen. ffmpeg comes from `tools/win` (pinned in `tools.toml` with
a SHA-256 and a notice), else the path, else Homebrew's folders.

## Build stages

1. Scaffold and read-only core (this commit): detection, DDC reads and policy, Argyll runner and wrappers, solve,
   analysis, results writer, report, `prepare-stick`, CLI.
2. Wizard, calibrate / verify / install / undo on Windows, Mac DDC and ColorSync install, `.app` packaging with `lipo`.
3. Assessment, matching, drift, online correction lookup, monitor files for the Samsung and LG.
