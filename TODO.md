# TODO

Minor edge cases and later work, found while building the wizard.

- Order of the next PRs (each lands, a real run gates the next): 2 correctness core (neutral pattern source, measurement
  saboteurs off, warm-up and measured settle time, correction matched to panel type, independent verification patches,
  stray light, find-the-meter with a line-up guide and a moved-meter guard, near-black averaging in thorough mode, plain
  errors, one run log, `doctor`), then a real run on the owner's MSI X50 and ROG PG27AQN with the colorimeter; 3 leave-
  behind (settings file export, edit, import, compare; native loaders; power test; preset scan; Check this screen's three
  levels: check, touch-up, full); 4 TVs; 5 menu-only settings and online data; 6 rename to Whitepoint, readability pass,
  CODE-MAP, Extras diet (six entries: Check this screen, Match my screens, Set up a TV, Day and night, Put things back,
  Save a problem report; the rest automatic or behind one Advanced row).
- One-button main path (PR 2, with the engine change it needs): the first screen names the screen it will calibrate
  ("Change screen", "All my screens" as a choice there) and offers "Quick calibrate" (primary) and "Full calibrate",
  each with one line and a time taken from real runs, and one quiet "More" row. One press runs to the end: line-up
  guide with an automatic start once the meter is on the target, warm-up, checks, calibrate, save in the screen and on
  the computer, leave-behind check, verify, report. The press is consent for the routine allow-listed changes (forever
  backup first; the report lists them with Put back); the engine still stops for a TV, a startup entry, an unverified
  control, a protective feature or a brand flag. Menu-only steps are gathered into one prompt with live readings. Quick
  vs Full is the only choice; the rest comes from data and readings and is stated in the report. Walk-away: progress
  with time left, no sleep or screensaver during the run, a chime at the end, Stop always puts everything back; any
  failure restores the state from before the press. Next visit the same unit gets "Check this screen" first. Target:
  one press (plus placing the meter) from opening to the report.
- PR 2, matching other screens to the one just calibrated: after Quick or Full the report screen's primary button is
  "Match <screen> to this one" (nearest first, capture devices never listed), the small white box on that screen, the
  kit starts when the meter lands, same depth as the run before, then the next screen, then "Done". The reference is
  what the main screen measured after calibrating (white xy, luminance, the measured grey ramp), any brand or panel
  type; mid-tones follow the reference's curve above the follower's own black (output-offset), not BT.1886 per screen
  (to reproduce the coordinator's `pg27aqn\match-msi.ps1`, Argyll `-G 2.4 -f 1`); the weaker screen sets the limits and
  says so (brightness with one "Lower both to 110?" default yes, black and contrast, gamut clamped to the common space);
  after the last screen one by-eye "Do the two whites look the same to you?" (Yes the default), stored per pair and
  labelled; the reference is kept with the unit so another computer can match to it later; "Change screen" picks any
  reference; each matched screen gets its own report and one line at the top of the main one ("Matched: ROG PG27AQN,
  white within 0.001, mid-grey within 1%").
- PR 2 also: the measured screen is always fully covered by the kit's own window for the whole run (calibration and
  verification): one uniform surround chosen by panel type from data (black for OLED and screens without dimming, the
  constant average level for dimming LCD TVs), never the desktop or another window; checked every patch. Measured on
  the ROG: black 0.147 cd/m2 with a black surround, 0.148 with white (dimming off); on OLED and dimming screens the
  surround changes readings a lot.
- PR 2 also, every screen during a measurement: the measured one fully covered (the surround and the patch, no taskbar);
  the kit's window moves to another screen, borderless full screen in a measuring mode (black, no taskbar or Dock,
  progress, time left, what is measured in plain words, the reading if it helps, Stop, dim grey text, accent only as a
  hairline); further screens plain black; one screen only: black and patch, a faint countdown in a far corner between
  patches, a sound at the end; everything put back exactly at the end, on Stop and after a crash. A "Keep using my
  other screen" switch (off by default) leaves them as they are and the report says so; the stray-light check reads
  black with the other screens dark and as they are, and above a data threshold says calmly "Light from your other
  screen is reaching this one" (lamps, windows and bias lights in the same check and sentence).
- PR 2 also, Refine: one button on the finish screen and in Check this screen when the score is under the ceiling;
  repeats measure, correct, measure on the residual (as `screen-lab\calibration\refine-srgb.ps1`: the grey ramp read
  through the current curve, the residual folded into the curve, `iccvcgt -i`, loader paused), a pass at a time, one
  line per pass ("pass 2: 0.42 to 0.31"), the best pass kept, time stated up front. It stops when a pass no longer
  beats the noise floor measured at the start (white, mid grey and near black read several times, plus the screen's
  drift, never below the meter model's published limits in data); inside it the report says "As accurate as this
  meter can measure" with that ceiling ("98, the most this meter can confirm on this screen"), never a claimed 100,
  and names what refining cannot reach (saturated colours need colour-managed apps or a LUT; black and contrast are the
  panel's). "What we did" from the settings difference of the export and compare model (PR 3).
- PR 2 also, one screen: a tiny progress track at the edge farthest from the meter, a constant-light marker moving
  along a fixed dim track (never a growing fill), time left in small dim text; the stray-light check reads black with it
  shown and hidden and falls back to between-patch only above a data threshold, recorded. A keep-out box around the
  patch (patch plus half its width each side, at least the meter body plus 20 mm, in data) holds only black and the
  patch: the pointer is confined to the other screens (cursor clip on Windows, the macOS equivalent), or with one
  screen hidden over the window and pushed out of the box; text stays outside it; each patch checks the box is clean
  and re-reads if not; the pointer is released at the end, on Stop, on window close, in a panic hook and on Esc.
- PR 2 also: a named lock on the meter, one process at a time, with "The meter is in use by another measurement"
  in place of Argyll's raw access error; never move another program's window (skip measuring tools' windows when
  clearing a screen), and notice when the kit's own patch window is moved or covered (position and occlusion checked
  each patch) and stop the run.
- PR 2 also: keep popups off the measured screen: with another screen present, make it the main display and move every
  window off the measured one for the run; the OS's do-not-disturb on (Windows notifications, macOS Focus); taskbar or
  Dock off the measured screen where the OS allows; the patch window topmost; all put back exactly, after a stop or a
  crash too, as part of the snapshot through the engine, one quiet line. One screen: do-not-disturb and the topmost
  patch only. A layout change resets the video-card curve on this PC, so reload and verify curves after moving the main
  display, before measuring.
- PR 2 also: record the refresh rate and VRR state with each calibration, a one-line "Set it to 500 Hz" through the
  refresh class when the rate is below the maximum, and in Full a short grey re-check at the other rate the person uses
  when the library flags the model; `doctor` readiness (stick complete and matching the pinned versions, free space,
  meter seen, library date), one line on the first screen only when something is wrong.
- PR 3 also: the guided path learns each menu control instead of hunting: lowest, highest and (if needed) middle
  readings with the ranges the person types, a fitted response, "Set Brightness to 37", one confirming read; fixed order
  (picture mode, colour space, temperature preset, gamma preset, brightness, RGB gains, brightness again); never past
  the point where 95 to 100 % steps clip; saved with the unit and as a "learned on one unit" model entry; Quick does
  only preset pick, brightness and white gains; one large-type instruction per screen that advances by itself when the
  reading shows the change. Other user accounts on the computer are named in the report as not covered, with how to
  cover them (no admin route).
- PR 4 also: a "What plugs into this screen" card for the sources the person picks (PS5 and Xbox HDR values from the
  measured peak and black, Windows HDR Calibration and SDR brightness, output range and 4:4:4, the TV input's enhanced
  format, game mode and HGiG), checked through the capture stick when present.
- Report and look, left from the sharp-report PR: the bottom bar's generic `Continue` should say what each step does
  (with the one-button path); the "best screen" goal measures each screen twice (its quick check, then the report's
  before on the hang step); the before is taken after the menu settings the set-up step asks for (said in the report),
  so a truly out-of-box before needs the hang step moved ahead of set-up; `--scale` is egui's zoom, a real 125 or 150 %
  Windows scale was not tried; the SF Pro weights on a Mac were type-checked, never drawn.
- Edges and corners (with the Extras diet): off by default, one opt-in at the end of a calibration and in Check this
  screen (5 or 9 positions, line-up ring at each, white, mid grey and black against the centre, lines in data in the
  ISO 14861 style), honest outcomes (calibrate at the centre; a model's uniformity switch measured on and off; normal,
  worth knowing, or ask the shop), black readings for bleed (the meter cannot see IPS glow), the map kept with the unit.
- PR 5 library data: bundled sources with their notices and pinned hashes (linuxhw EDID index, hwdata pnp.ids,
  ddccontrol-db as read-only hints, the DisplayCAL corrections we use, MonitorPicks panel labels; GPL data as separate
  unmodified files), lookups only for one linuxhw file and one DisplayCAL query per unknown model, cached, never
  blocking; review-site facts by hand only (no fetcher) as optional model fields with source and date: recommended
  settings as a first guess, gamut, brightness, contrast, dimming, firmware traps and the review's post-calibration
  numbers shown in Details beside this unit's ("A reviewed unit reached 1.1; this one reached 0.9"), a review link the
  person can open, and a "models to look up" list in the store.
- Every finding says how to fix it on the person's own device (data shape in PR 2a: `data/howto.toml`,
  `src/howto.rs`; entries fill in over time). A finding card is: what is wrong in one sentence, why it matters for the
  result in one clause, the steps for this device (model, then family or platform such as webOS version, Tizen year or
  Google TV, then brand, then generic; menu paths or button sequences in the device's own words, each with a source and
  a verified mark; unverified shows "These steps are for <brand> in general; yours may differ slightly."), and "Check
  again", which re-reads or re-measures and clears the finding by itself. Where the engine can make the change it
  offers that first ("Set it to 500 Hz") and the steps are the fallback. Computer-side fixes (resolution, refresh,
  output range, HDR, scaling) use OS and GPU entries (Windows Settings, NVIDIA, AMD and Intel panels, macOS Displays).
  Optional steps that improve the result carry one "Recommended" label with their benefit in one line, as the default
  path with Skip beside it (skipping never blocks; the report says what was skipped and what it cost); the list is in
  `data/howto.toml [[recommended]]` and one rule applies it, never to a step whose benefit the kit cannot say for this
  screen: TV developer mode, dark room, warm-up finished, other screens dark, protective features paused, the TV's PC
  input label or enhanced format, DDC/CI on. TV developer mode: the brand's official steps (Google TV build-number taps
  and network debugging; LG's Developer Mode app and account; Samsung's Apps-screen code and host IP), the lines "it
  stays on until switched off" and "on some sets it lets other devices on the network connect", and at the end "Turn
  developer mode off again" (default off again on someone else's TV, left as found where it was already on); the
  report notes if it was left on. A task with no entry for a model goes to "models to look up"; "Tell the kit how" stores a person's
  steps for that model as unverified. Tasks so far: enable_ddc_ci, enable_developer_mode, set_input_enhanced_format,
  turn_off_eco_sensor, set_refresh_rate, set_resolution, turn_off_dynamic_contrast, set_picture_mode, pc_input_label,
  game_mode, hdcp_off, service_menu_entry, turn_off_notifications. Silent when nothing is wrong.
- After 2b, the service menu (monitors only; TVs excluded by the fixed deny list, with the reason): one switch under
  Advanced, "Use the monitor's service menu", off by default and back to off for every new screen. Its text gives the
  benefit for this screen first, from data and the readings ("Its service menu can correct the white in sRGB mode, so
  consoles get it too. On this screen that would remove a white error of 3.1."), or "Nothing to gain on this screen".
  Turning it on needs the held button and one plain warning (what a service menu is, that it can hold the factory
  calibration, that some changes cannot be put back, that the kit only guides). The kit always looks, read-only: the
  library entry, the brand's known entry methods, learned records, the capability string and a DDC read sweep (never
  factory or unlock writes, never a key press). Greyed out with its own sentence naming what was tried when no way in
  is known (with a small form to record a button combination as learned and unverified), for a TV, for a model whose
  only known items are "do not touch", and when nothing would be gained. With it on, only verified, exactly reversible
  items: the current value typed in first (and an optional photo) into the forever backup, set-low, set-high, measure,
  confirm; other items named "do not touch" (panel type, timing, EDID, ageing or burn-in modes, resets). The report marks
  each change "made in the service menu, by hand" with its old value; Put back shows the value to type back. "What this
  monitor's service menu is known to contain" sits in Details with sources even with the switch off. Researcher
  findings go into data only after the coordinator's review. Entry methods are the maker's own, official ways only.
  Research (Notes `Research\PC and tools\Monitor service menus.md`): no source shows a measured accuracy gain; the gains
  there sit in the same stage as the User gains; on ASUS and LG values are often lost at power-off or an input switch,
  and on ASUS entering may load defaults; values are per unit with no published defaults; nothing is known for the
  PG27AQN or the MSI X50. So the benefit sentence says "No benefit is known for this screen" in the common case and the
  switch stays greyed out with that reason; the read-only "known to contain" view stays; the only by-hand candidates
  are sRGB-mode brightness and overdrive on named scaler-based ASUS models, every page photographed first, with the
  leave-behind check told the value may vanish at power-off; never in data: panel or model selection, timing, EDID,
  ageing, burn-in or factory-mode toggles, OLED counters, NVRAM init, any reset inside the menu. Build only the switch,
  its reasons and the read-only view.
- After 2b, capture devices, inside the signal check ("Check a capture device"), no new Extras entry: (1) first a
  blocked or empty signal check (all black, a "no signal" or HDCP frame), a notice only then: it says the picture is
  protected, then that device's official steps, then stops. (PS5, PS4, Xbox Series and One: "close the streaming app",
  Switch and Switch 2, Steam Deck, Apple TV, sticks and set-top boxes.) A PC source gets no protection text at all; its
  "no picture" notice lists only the real causes: the wrong output selected, a resolution or refresh rate the device
  cannot take, the device in use by another program, a protected video window on that output. Every notice in the kit
  says nothing about a possible problem that is not present. The person's device is picked once from a
  short list. The steps come from one data table per device: the maker's own ways only (a settings switch, or a
  documented button press or combination: which buttons, held how long, at power-on or not), each step with its source
  and a verified or unverified mark, shown as plain numbered steps with the device's own button names. The same step
  format holds service-menu entry methods. Where no official way exists: "This cannot be turned off on this device".
  Never a splitter, stripper, patched firmware or any way round protection. (2) The
  kit shows its own patches full screen on the output feeding the card (looped PC HDMI out to the card: the Elgato 4K
  Pro, the Pengo stick), grabs raw frames (uncompressed where offered; `screen-lab\pushfps-tests\` elgato-grab.ps1,
  wedge.ps1, nv-range.ps1, raw YUY2 through ffmpeg dshow; the Elgato crushed levels until the GPU output range was set
  explicitly), averages each patch over frames: a grey ramp with the steps next to black and white, primaries and
  secondaries at several levels, the ColorChecker. (3) Plain diagnosis, each with its fix for the software named (OBS,
  the Elgato utility, PushFPS): range, BT.601 used for BT.709, subsampling, bit depth and banding, a tone curve in the
  card or driver, scaling or sharpening, HDR tone-mapped to SDR, dropped or repeated frames; re-run to confirm. (4) A
  correction LUT (.cube for OBS's Apply LUT) for what settings cannot fix, checked by capturing through it; compression
  and subsampling named as beyond a LUT. (5) Console end to end: the console's own PNG screenshot of a still frame as the
  reference, aligned with the captured frames (small crop and scale search), region averages and a per-channel curve;
  SDR only until proven ("PC-fed check only" for HDR), PNG not JPG, still frames only; the PS5 "Adjust HDR" and Xbox HDR
  calibration screens as fixed references. (6) Its own before and after page ("Captured black was lifted to 6 %. Now
  0 %."), and for a capture-and-view chain (PS5, Elgato, PushFPS, MSI) two lines: the numbers arriving are right, the
  screen shows them right. Capture devices stay out of screen calibration and the start-up findings.
- Parked: Linux port (nobody the kit is for uses it today; shared modules stay portable), ageing and wear tracking,
  replay of recorded runs, twin copy, HDR colour-volume extras, re-check reminders, vendor paths for Gigabyte, Acer,
  BenQ and Dell, the TV's own pattern generator (LG and Panasonic only, protocol varies by model), a portable "match
  this reference" target file.

- Next PR, "everything sticks" (the rule at the top of CLAUDE.md), not built yet: (1) the kit decides visiting or
  resident (a TV, a screen that is not this computer's usual one, else one plain question "Does this screen stay with
  this computer?"); visiting writes the whole result into the screen (picture mode, backlight, colour temperature, 2-
  and multi-point white balance, gamma preset, colour space, game and processing switches) by a verified network or DDC
  path or guided menu steps, never a profile; resident writes the screen first, then copies the profile into the OS
  store and checks no path points at the stick. (2) A leave-behind check as the last step: read everything again,
  check the installed profile is on the internal disk, the screen's default and loaded by the OS loader, then the power
  test and the measured fingerprint, then one line per setting "Saved in the TV / monitor / on this computer". (3) Per
  input and per mode memory from brand data (input, SDR, HDR, Dolby Vision, Game), "apply to all inputs" where the
  brand has it, and the report names what is not covered. (4) The report shows what the screen's own controls reached
  and, resident, what the profile adds, both measured. (5) Unknown brands: generic DDC, fingerprint, live guided menu
  steps ("lower Blue gain, I will say when to stop") and learn mode. (6) A saboteur list in TOML checked at the end
  (eco and ambient sensors, dynamic contrast, energy saving, auto or AI picture, motion smoothing, HDR auto-switch,
  firmware picture reset; Night Light, True Tone, Night Shift, Auto HDR, vendor apps reloading their own profile). (7)
  Resident: a copy of the report and the undo backup also on the computer so undo works without the stick. The vendor
  read paths and learn mode are on the `vendor-read` branch.
- TV PR after that, "write it into the set": src/tv today has LG ssap, Sony REST and Samsung IP Control requests behind
  the guarded `Link` with only the dry-run transport, plus ADB for the kit's own pattern app. To build: a per-brand
  ladder in data (first verified rung wins, all through the engine with read-back): (1) the set's settings API; (2)
  Android TV over network ADB: documented `settings` keys (unknown keys read-only), else one generic menu walker fed by
  data (setting, label synonyms per brand and language, expected value) that opens the picture settings, reads the
  screen with `uiautomator dump`, moves with key events and dumps again to confirm, refusing when the dump does not show
  what it expects and never entering service or factory menus; (3) webOS and Tizen: the same walker over remote keys only
  where the API's get or the meter confirms, else guided steps with live readings. Monitors run no code: DDC or the
  brand's USB path, then guided steps. A full settings snapshot first, per input and mode, `tv::link::fixed_deny` stays,
  the leave-behind check after a power cycle with the link gone, ADB authorisation and helpers removed at the end unless
  kept; developer mode offered with one sentence, guided steps the default. No menu walker on LG or Samsung. Android
  export also dumps `settings list system|secure|global`, readable vendor picture providers and `dumpsys` of the picture
  service (raw dump kept, known keys labelled from data); definitions per model come as data from an offline library task.
  Patch style by panel (about 18 % average picture level for dimming LCD TVs, 10 % window for OLED) and per-brand point
  sets in data (Samsung 2-point 20/100 SDR and 30/80 HDR; Sony 20-point and 6-colour where the mode has them; LG 26-point
  SDR and 20-point HDR, not 42-point with this meter).
- PR 2, safe colour for static elements: everything the kit draws on a measured or covered screen (progress track,
  countdown, the measuring page on the other screen, the line-up box while waiting) follows rules kept in data per panel
  type: neutral dim grey only (equal R, G, B, about 8 to 12 % signal on a self-emissive panel, never the accent);
  nothing perfectly still on a self-emissive panel (shift track and text a few pixels about once a minute); the white
  line-up box dims after a couple of minutes of waiting and brightens when the reading shows the meter approaching; small
  and constant so it trips no static-logo or limiter dimming, and the black read with the track shown and hidden decides
  whether it stays up during patches (between patches only where the library says a protection cannot be paused); the
  measuring page on an OLED follows the same rules; any protection the kit paused is restored after the run and said in
  one line. Panel type from the library, DisplayID or the black reading (zero black is self-emissive), else the
  self-emissive rules.
- Make it stick (settings that survive a restart), what real runs showed and what is still owed. Run on the PG27AQN, 1 Dec
  2026: the save through the engine (brightness 104 to 105 and back, each followed by `SaveCurrentSettings`, each read
  back, a `ddc_save` row each), the measured fingerprint (sRGB mode, dimming off, black 0.148 against 0.148, white
  127.8 cd/m2, primaries within 0.003 of sRGB) and the sweep. Still to do on real hardware:
  - The save on the MSI X50 (its capability string lists 0C, nothing was written to it) and the macOS raw message (`0x81
    0x0C` over IOAVService, framed like every other write there) on an external monitor.
  - The power test: switch the PG27AQN off and on after a save and read again (its evidence so far is the owner's report
    that it forgot every DDC change until SaveCurrentSettings was sent), then the same after a computer restart (does the
    refresh rate drop to 480 Hz on the X50 again, and do the screens keep their keys?). Its `forgets` verdict and the
    brand entries marked `guess = true` in `data/persist.toml` (LG, Samsung, Dell, Gigabyte, Acer, AOC, BenQ and the vendor
    program names) are settled by it, per brand.
  - Sign-in: the opt-in and its check exist (`startup-check --at-sign-in --apply`, stored in `Displays/persist.json`), but no
    sign-in entry is created. A Windows Run key or a Startup shortcut, or a macOS LaunchAgent, would be a persistent change
    to the computer outside the safe-change engine (it needs its own class, log row and put-back), points at a stick whose
    drive letter changes, runs nothing when the stick is out, and cannot be tried here under the safety rules (nothing
    that changes the owner's profiles, loader or sign-in). Build it as an engine class with its own card and undo, then
    test it on a spare account.
  - The fingerprint's "dimming on" side and its brightness-limiting window are untried: the thresholds in
    `data/fingerprint.toml` (2x dimming ratio, 0.02 xy tolerance, the 10% window and its `-P` scale) agree with the
    measured "off" state, and the "on" side rests on the owner's earlier PG27AQN numbers (black 0.021 against 0.166). Not
    run on an OLED, where the dimming check is skipped.
  - The sweep (`ddc-sweep`) ran on the PG27AQN: 48 codes answered in under 4 s. Its baseline is the last power test, so a
    legitimate change since then shows as a hint.
  - The read-back after a save proves the monitor still answers with what was set, not that it survives a power-off; only
    the power test does. A monitor that rewrites a value when it saves (rounding) stops the job with the read-back error.
  - An HDR screen hands out no monitor writer (as before), so no put-back or save reaches it while HDR is on.
  - Every measurement stops with "the colorimeter is in use" when another colour tool runs, but nothing checks that the
    patch window is still on the measured screen for each patch (another program can move it).
  - Changing the Windows display layout dropped the PG27AQN's video-card curve and nothing reloaded it; "Since last time"
    and `check-setup` catch that (the curve reads NOT loaded). Which Windows mechanism reloads it without the kit running
    is not found yet.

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
- The window uses the system's own font (Segoe UI, SF Pro on a Mac, `data/ui/look.toml`); SF's weight axis through
  `wght` was type-checked, never drawn on a Mac. Still to do: the line drawings in `data/pictures/`, the Figma frames.
- The `ref_limits` brightness reach is an estimate from the DDC maximum.
