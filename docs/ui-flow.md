# Screen Flow

How the program looks and talks, screen by screen. The person using it is not an expert. They are standing at
someone else's desk with a colorimeter in one hand. Every screen asks for one thing, says what to physically do,
and shows how far through they are.

This file is the design. The words on each screen live in `data/ui/en.toml` (keys are given beside each screen);
monitor-specific advice lives in `data/monitors/*.toml`; targets in `data/targets.toml`. Changing any of them needs
no rebuild. Everything here is buildable with plain egui (see "Building it in egui" at the end).

## Contents

1. Design read and the reasons behind it
2. What was taken from other apps
3. The frame every screen shares
4. Palette, type and spacing
5. The screens, in order
6. Matching: reference and best-screen flows
7. Things that can go wrong, on any screen
8. The report page
9. Building it in egui

---

## 1. Design read

Reading this as: a step-by-step tool for a non-expert at a stranger's desk, in a quiet, instrument-like style,
dials ENERGY 1 / RHYTHM 1 / MOTION 1.

- Calm and uniform on purpose: the person is concentrating on a device and a monitor, not on the app.
- The app's own colours must not fool the eye. It is drawn on the very screen being calibrated, so every grey is
  exactly neutral (red = green = blue) and there is one accent only, used for the next action.
- The one rich moment that belongs to this product: the **white target**, a small round target that shows where
  the screen's white sits compared with the goal, as a dot. It appears while adjusting, on the result, in the
  matching view and in the report. That is the identity motif; nothing else is decorated.
- Big type: the person often reads from a step or two away while holding the colorimeter.

Decisions and their one-line reasons (R-31):

| Decision | Reason |
|---|---|
| Neutral greys only (no blue-tinted greys) | Tinted chrome on an uncalibrated screen misleads the person judging white. |
| One blue accent | Blue reads as "the next action" on both themes and is not orange or purple (owner rule). |
| No warning colour | The usual amber is too close to orange; warnings use an icon, a bold first line and a hairline box instead. |
| Inter for text | Very legible at large sizes and open licence, so it can be embedded in the binary. |
| JetBrains Mono only for figures in lists | egui cannot switch on tabular digits, so a mono keeps numbers in columns lined up. |
| One column, 640 wide | One step at a time; long lines are hard to read from a distance. |
| No cards | The window is the container; groups are separated by space and a hairline. |
| Line drawings for physical steps | The person needs to see where the colorimeter goes, not read about it. |

## 2. What was taken from other apps

Studied in Appllama (December 2026, 6 credits). Saved pictures: `docs/research/appllama/`.

- **Well AI, Heart Rate Measurement flow** (screens `oth_got2t`, `oth_t9s7i`, `oth_2u2xq`;
  `wellai-place.png`, `wellai-measuring.png`, `wellai-result.png`). A guided measurement with a physical action,
  the closest match to holding a colorimeter on a screen.
  - Taken: a drawing of the hand and device showing where to put it; while measuring, one big live value, one
    status line and a thin progress bar with a percentage; the result as one big number with a three-band scale
    (low, normal, high) and the band limits printed under it; detail rows with the value at the right edge.
  - Left: the purple accent, the red pulsing dot, the "Congratulations" paragraph, status shown as a coloured word
    alone, a system dialog over the instruction.
- **TotalAV, Smart Scan** (`onb_gtrg0`, `totalav-scan.png`).
  - Taken: a row of stages under the progress so the person knows what comes after this part.
  - Left: the huge orange ring, the large percentage as decoration, the brand header.
- **Bolt, Identity Verification** (`oth_4ug9w`, `bolt-verify.png`).
  - Taken: one picture, one title, one sentence saying how long it usually takes, one button.
  - Left: the 3D shield illustration.

Also checked against the platform's own: macOS's Display Calibrator Assistant (Displays settings, Colour
Profile, Calibrate) uses one step per page with Go Back and Continue at the bottom right, which is what this flow
keeps. Windows' own Display Colour Calibration (`dccw`) does the same with Back and Next. Both are the tools the
person may have seen before, so the button placement matches them.

## 3. The frame every screen shares

```
+--------------------------------------------------------------+
| Step 4 of 9: Set the brightness              LG 27GL850  (1) |  top strip, 48 tall
| ==========================-------------------------------    |  progress bar, 4 tall
|                                                              |
|          [ content column, 640 wide, centred ]               |
|                                                              |
|   Title, 32                                                  |
|   One or two lines of body, 18                               |
|                                                              |
|   Drawing / live reading / list of choices                   |
|                                                              |
+--------------------------------------------------------------+
| Back                                  [ Primary action ]     |  bottom bar, 72 tall
+--------------------------------------------------------------+
```

- **Top strip**: the step name on the left ("Step 4 of 9: Set the brightness"); on the right, the screen being
  worked on and its number in a small circle (the same number the program flashes on that screen when asked
  "Which one is this?"). The step count is real: it is computed from the chosen path, so it never jumps backwards.
- **Progress bar**: thin, accent fill on a hairline track; it moves with one 200 ms ease when a step changes.
- **Content column**: 640 wide, centred, scrolls if the window is short. Nothing floats over it.
- **Bottom bar**: Back is a quiet text button on the left; the one primary action is on the right. A second
  action, when there is one, sits left of the primary as a secondary button. Enter presses the primary,
  Escape is Back.
- **Window**: opens at 1000 x 720, minimum 720 x 560; at the minimum the column fills the width with 24 side padding.
- **While a step runs** (measuring), Back becomes "Stop" and asks before stopping.
- **Keeps the screens awake** for the whole session (Windows: `SetThreadExecutionState`; Mac:
  `IOPMAssertionCreateWithName`). No setting is changed to do this.

## 4. Palette, type and spacing

### Colours

All greys have equal red, green and blue. Text pairs were checked with the WCAG formula.

| Token | Light | Dark | Use |
|---|---|---|---|
| `page` | `#fafafa` | `#141414` | window background |
| `raised` | `#f0f0f0` | `#222222` | selected row, input, secondary button |
| `hairline` | `#e0e0e0` | `#2e2e2e` | dividers, box outlines, progress track |
| `text` | `#171717` | `#ededed` | titles and body |
| `text-2` | `#525252` | `#a3a3a3` | descriptions under a row |
| `text-3` | `#6b6b6b` | `#8a8a8a` | meta only (time left, file names); 5.1:1 and 5.3:1 |
| `accent` | `#1d5fbf` | `#6ea8fe` | primary button, progress fill, selection, the target ring's goal |
| `on-accent` | `#ffffff` | `#0f0f0f` | text on the accent; 6.1:1 and 7.9:1 |
| `good` | `#1a7f4b` | `#4cc38a` | "Within target" mark, with a tick icon and words; 4.8:1 and 8.3:1 |
| `bad` | `#c62828` | `#e5484d` | "Not working" mark, with a cross icon and words; 5.4:1 and 4.7:1 |
| `edge` | `#8c8c8c` | `#6e6e6e` | control outlines (secondary buttons, the modal frame); 3.2:1 and 3.6:1 on `page` |
| `accent-hover`, `accent-down`, `pressed` | | | the primary and secondary buttons' hover and pressed fills |

- Warnings have no colour of their own: a triangle icon in `text`, a bold first line, a hairline outline.
- The theme follows the system (egui `ThemePreference::System`). During measuring the window turns to the dark
  palette whatever the system says, so the app does not light the room.
- No gradients, shadows, glows or textures anywhere.

### Type

- The system's own interface font, Segoe UI on Windows and SF Pro on a Mac, Regular and SemiBold, loaded at start
  with hinting on and sub-pixel binning off (`data/ui/look.toml`): egui's built-in Ubuntu Light has no hinting and its
  thin strokes land between pixels at 100 %, which was the soft look. Cascadia Mono or Consolas for figures only.
- Sizes (egui points, `data/ui/look.toml`): title 26 SemiBold; section 18 SemiBold; body 16; row description and meta
  14; button 15 (SemiBold on the primary); hero reading 44 SemiBold; score 28.
- Sentence case for headings and buttons. The program's own name and the report's title take a capital on
  every word ("Monitor Calibrator", "Calibration Report"), as the owner names pages.

### Spacing and shapes

- 4-point grid. Title to body 8; body to content 24; between rows 0 with a hairline; between groups 32;
  above the bottom bar 32.
- Choice rows 68 tall (label and one line of description); simple rows 52; buttons 40 tall with 16 side padding
  (12 for the quiet text button). Every 1-px line is drawn on a pixel centre and every button and progress bar on
  whole pixels, so nothing smears across two pixel rows.
- Radius 8 on buttons, inputs and rows; 10 on the callout box (filled `raised`, hairline edge); 14 on the Changes card,
  undo sheet and "Something looks wrong?" windows (24 padding, the page behind dimmed). Nothing is pill-shaped.
- Title area: the step's name in SemiBold on the left, "Step n of m" on the right, a 3-px progress line the full width
  of the window under both. The bottom bar has a full-width hairline above it.
- States: every button has rest, hover, pressed, focus (a 2-px accent ring) and disabled (no-entry cursor); every
  clickable thing shows the pointing hand; Escape closes the card, the sheet and the list; with "reduce motion" on in
  the system, nothing animates.
- Icons are drawn (tick, cross, warning, info, chevrons), 20 px, always beside a word, never alone.

## 5. The screens, in order

The standard path (calibrate every screen to a target) has these steps. The step count in the top strip counts
only the ones on the chosen path. "Per screen" steps repeat for each screen and the top strip names it.

| # | Screen | Key |
|---|---|---|
| 1 | Welcome | `welcome` |
| 2 | Plug in the colorimeter | `plug_in` |
| 3 | Get the room ready | `room` |
| 4 | What would you like to do? | `goal` |
| 5 | Your screens | `screens` |
| 6 | Choose the target | `target` (standard path only) |
| 7 | Set up this monitor (per screen) | `monitor_setup` |
| 8 | Hang the colorimeter (per screen) | `hang` |
| 9 | Check for automatic dimming (per screen, when needed) | `dimming_check` |
| 10 | Set the brightness (per screen) | `brightness` |
| 11 | Set the white (per screen, when possible) | `white` |
| 12 | Measuring (per screen) | `measure` |
| 13 | Checking the result (per screen) | `verify` |
| 14 | This screen is done (per screen) | `screen_done` |
| 15 | All done | `finish` |

Before step 1, if the last session did not finish, the program shows **Putting things back** (section 7).

### 1. Welcome `welcome`

- **Title**: Monitor Calibrator
- **Body**: Makes the screens on this computer show colours the way they should, and can make several screens
  look the same. You will need the colorimeter and about 30 minutes for each screen.
- **Below**: three plain lines, each with an icon:
  - "Nothing is installed. It runs from this stick."
  - "Every setting it changes is saved first, so you can put it back."
  - "It never needs an administrator password. If one step would, it asks you first."
- **Buttons**: `Calibrate` (primary, the one big button of the main path). `Extras` (secondary, opens the Extras screen
  below). Nothing else is on this screen but the screens due a check.
- **Working**: while the window appears, the program checks the stick's tools quietly. Start is enabled once done
  (under a second) and once the start-up look below has finished.
- **Measuring tools missing** (a development checkout, or a stick made without them): "The measuring tools are not on
  this stick yet." with a line saying the kit can download them (about 35 MB, checked against the copy it expects) and
  one button `Get the measuring tools`, which runs the pinned, SHA-256 checked download of `prepare-stick` for this
  computer only and then looks for the screens again. If the download fails (offline): "The measuring tools could not
  be downloaded. Check that this computer is online and try again, or copy the stick again from the computer it was
  made on." `Calibrate` stays disabled until the tools are there.
- **Since last time** (only when there is news; `since` in `docs/screens/`): once the screens are found, the window looks
  at each against what the kit last left on it (read-only, `Check my setup`'s own job). Under the three lines, per screen
  that needs attention: "The calibration is not on <name> any more." with `Load it again`; "Running at 480 Hz. It can do
  500 Hz." with `Set to 500 Hz`; "<name> is not as the kit left it." with one line per setting ("Brightness is 80 now, as
  it was before the kit changed it. The kit set it to 38.") and `Put the monitor settings back` (one Changes card, then the
  monitor is told to keep them). A monitor known to forget says so, with the opt-in `Put my settings back when I sign in`
  (a tick, off, with a "What this does and what it cannot do" disclosure). A power test that is waiting for its second half
  is named. Nothing is shown when all is as the kit left it.
- **Mac only**: if the app was moved off the stick into a folder macOS has locked (app translocation), the line
  "Open it straight from the stick, not from Downloads" appears with the folder path.

### 2. Plug in the colorimeter `plug_in`

- **Title**: Plug in the colorimeter
- **Body**: Use a USB port on the computer itself, not a hub or the monitor's port. Leave the lens cap on for now.
- **Drawing**: the colorimeter, its cable and a USB plug going into a laptop side and a desktop back.
- **States**:
  - Waiting: a small line under the drawing, "Looking for it", with a slow progress dots row. No button needed;
    the program listens for the device.
  - Found: a tick and "Found the ColorChecker Display Pro" with its serial in meta text. `Continue` becomes
    the primary button. It does not jump on by itself, so the person is not surprised.
  - In use elsewhere: "Another program is using the colorimeter. Close Calibrite PROFILER (or any other
    calibration program) and it will show up here." No button; it retries by itself.
  - Not found after 20 seconds: "Still not found. Try another USB port, or unplug it, wait five seconds and plug
    it back in."
  - Wrong device: "This is a <name>. This kit is set up for the i1Display Pro family." `Continue anyway` as a
    secondary button only if ArgyllCMS supports it.
- **Buttons**: `Back`, `Continue`.

### 3. Get the room ready `room`

- **Title**: Get the room ready
- **Body**: Screens drift for the first half hour after they are switched on, and room light gets into the
  readings. These steps make the result last.
- **List** (each row: what to do on the left, its state on the right):
  - "Screens on for at least 30 minutes": right side shows `Start a 30 minute timer` or, once started, the time
    left. A quiet link under it: "They have been on a while".
  - "Dim the room and turn off lamps that shine on the screens": a tickbox.
  - "Turn off night light and automatic brightness" (Windows): read from the system where Windows exposes it;
    otherwise a tickbox and `Open display settings` (opens `ms-settings:nightlight`).
  - Mac only: "Turn off True Tone, Night Shift and automatic brightness while measuring. You can turn them back on
    afterwards." Button `Open Displays settings` (opens the Displays pane). A tickbox per item, because macOS has no
    public way to read them.
  - "This program keeps the screens awake while it works": informational, tick shown already.
- **Buttons**: `Back`, `Continue`. Continue works with unticked items; the result page then notes which ones
  were skipped.

### 4. What would you like to do? `goal`

- **Title**: What would you like to do?
- **Three choice rows** (64 tall, a radio mark on the left):
  - **Make every screen accurate**: "Sets each screen to the standard that photos, films and websites are made
    for."
  - **Match my screens to one I trust**: "For example a MacBook, iMac or iPad. The others are set to look like it."
  - **Find the best screen and match the others to it**: "Checks every screen, says which is most accurate and
    why, then matches the rest. You can pick a different one."
- **Buttons**: `Back`, `Continue`. The first row is already chosen when the screen opens, so Continue works at once.
- The two matching choices continue in section 6 and rejoin at step 7.
- The television is not a row here: it is on the Extras screen, which chooses that goal and skips this screen.

### 5. Your screens `screens`

- **Title**: Your screens
- **Body**: Tick the screens to work on. Press `Show numbers` if you are not sure which is which.
- **One row per screen**, from EDID and the system display list:
  - Left: tickbox, number circle, the model name ("LG 27GL850"), then a description line:
    "27 inch, DisplayPort, 2560 x 1440". For a laptop or iMac: "Built into this Mac".
  - Under it, only when something needs attention, a warning line with its own small button:
    - "Running at 59 Hz. It can do 144 Hz." `Set to 144 Hz` (Windows: `ChangeDisplaySettingsEx` for this
      display; Mac: `CGDisplaySetDisplayMode`). Applied only when pressed.
    - "HDR is on. Calibration needs it off for now; you can turn it back on later." Windows: `Turn HDR off`
      (DisplayConfig, current user, no password). Mac: `Open Displays settings` with "Choose a preset that is not
      HDR, for example Apple Display (P3-500 nits)" for XDR screens.
    - "Can be adjusted from here" or "Use the monitor's own buttons for brightness": whether DDC works, said
      once, quietly, in `text-2`.
    - Built-in screens: "Brightness is set with the keyboard keys" (no DDC on built-in screens).
- **Buttons**: `Show numbers` (secondary; puts a large number in the corner of each screen for 4 seconds),
  `Back`, `Continue` (disabled until at least one screen is ticked; the reason is shown under it).
- **Empty**: "No screens found. Check the cables, then press Look again." Button `Look again`.

### 6. Choose the target `target`

Standard path only. Targets come from `data/targets.toml`.

- **Title**: How bright is the room usually?
- **Body**: Screens should be about as bright as the room around them. The colours are set to the standard
  either way.
- **Choice rows**:
  - **Dim**: "Evening light or a dark room. Brightness 80." (target 80 nits)
  - **Normal**: "An ordinary room. Brightness 120." (default)
  - **Bright**: "A sunny room or an office. Brightness 160."
- **One tap in** (`More choices`, a disclosure under the rows): white point (Standard daylight, D65, is the default),
  tone curve (Standard 2.2, or 2.4 for a dark room), and "Keep the screen's own brightness".
- **Buttons**: `Back`, `Continue`.

### 7. Set up this monitor `monitor_setup` (per screen)

- **Title**: Set up the LG 27GL850
- **Body**: A few of the monitor's own settings fight calibration. Change these with the buttons on the monitor.
- **Numbered list**, read from the model's data file. Each line is a physical action with the menu path:
  1. "Press the joystick under the logo to open the menu."
  2. "Picture > Picture Mode > Custom."
  3. "Picture > Picture Adjust > SMART ENERGY SAVING > Off."
  4. "Picture > Game Adjust > Black Stabilizer > 50."
  For a model with no data file, a general list: "Choose the picture mode called Custom, User or Standard";
  "Turn off eco, energy saving and dynamic contrast"; "Turn off any automatic brightness or light sensor";
  "If there is an sRGB mode, choose it" (wide-colour screens).
  For OLED screens: "Turn off screen saving features such as OLED Care or pixel shift while measuring, and turn
  them back on afterwards." (These dim still pictures and spoil the readings.)
- **When DDC works**, a line above the list: "Saved this monitor's current settings so they can be put back."
  This happens on entering the screen. Only standard codes that the monitor lists are ever read or written
  (brightness, contrast, colour preset, red, green and blue gain, gamma when listed); never manufacturer codes.
- **Buttons**: `Back`, `Done`.

### 8. Check for automatic dimming `dimming_check` (per screen, when needed)

Shown when the model data says the screen has local dimming or a variable backlight, or the model is unknown and
the panel is LED with HDR support.

- **Title**: Check for automatic dimming
- **Body**: Some screens dim parts of the picture on their own. That spoils calibration. This check takes about
  a minute.
- **Drawing**: the colorimeter in the centre of a black patch, first with a black surround, then a white one.
- **Working**: the measured screen shows the patches; this screen shows "Reading black on black" then "Reading
  black on white", with a progress bar.
- **Done, passes**: tick, "No automatic dimming. Carry on."
- **Done, fails**: warning box, "This screen dims by itself. Look in its menu for Local Dimming, Variable
  Backlight or Dynamic Contrast and turn it off, then check again." Buttons `Check again` (primary) and
  `Carry on anyway` (secondary; noted in the report).
- Comes after the colorimeter is hung (step 8), because it reads the screen.

### 9. Hang the colorimeter `hang` (per screen)

- **Title**: Hang the colorimeter on the screen
- **Body** (numbered physical steps beside a drawing):
  1. "Turn the diffuser arm away from the lens, so the lens is bare."
  2. "Tilt the screen back a little."
  3. "Hang it from the cable over the top of the screen, lens flat against the middle of the circle."
  4. "Slide the counterweight on the cable up against the back of the screen so it does not swing."
  For a laptop: step 3 says "Lay the lid back a little so it rests flat in the middle of the circle".
- **On the measured screen**: a dark grey screen with a thin white circle in the centre, so the person knows
  where. The circle sits where ArgyllCMS will draw its patches.
- **Working**: once the person presses `It is in place`, the report's "before" is measured: the verification's 87
  patches on the screen as found (no change by the kit yet, the curves as loaded), about 3 minutes, kept as
  `before.ti3` in the run folder. A failed reading shows the error below.
- **Error**: "It is not reading the screen. Check the diffuser arm is turned away and the lens touches the
  screen." Button `Try again`.
- **Buttons**: `Back`, `It is in place`.

### 10. Set the brightness `brightness` (per screen)

- **Title**: Set the brightness
- **Hero**: the live reading, 56 point: "118", with the label "Brightness" above and "Aim for 115 to 125" below.
  One plain line: "Nits measure how much light a screen gives off."
- **Gauge**: a horizontal track with the goal band in `accent` at 25% opacity and a marker for the reading,
  moving with a 150 ms ease. Three words under it: "Too dim", "Good", "Too bright".
- **Ways to change it**, depending on the screen:
  - DDC works: `Set it for me` (primary). It steps brightness (code 0x10) and watches the reading until it is in the
    band. A slider under it for fine control.
  - No DDC: "Use the monitor's buttons: Menu > Picture > Brightness. Watch the number above." Path from the model
    data when known.
  - Built-in screen: "Use the brightness keys on the keyboard. Watch the number above."
- **States**:
  - Reading: live, about twice a second.
  - In the band: tick and "Good. Leave it there." `Continue` becomes primary.
  - Cannot reach it: "This screen gives at most 96 nits. It will be calibrated at its brightest." `Continue` stays
    enabled. Noted in the report.
- **Buttons**: `Back`, `Continue`.

### 11. Set the white `white` (per screen, when possible)

Shown when the screen has red, green and blue gain controls (over DDC or in its menu). Otherwise skipped, and the
profile corrects white on its own.

- **Title**: Make white look white
- **The white target**: a 240 x 240 round target. The centre ring (accent) is the goal; the dot is the screen's
  white now, with a faint trail of the last few readings. Outer rings mark "close" and "far". Under it, in words:
  "A little too blue" / "A little too green" / "Right on target".
- **Ways to change it**:
  - DDC works: `Set it for me`. It solves the gains (the method from `cal-lib.ps1`), writes them, re-reads, and
    repeats until the dot is in the centre ring. Each round shows "Round 2 of up to 5".
  - Monitor menu only: "Open Menu > Colour > User. Lower blue by 2 and watch the dot." Advice is worked out from
    the reading each time.
- **States**: working (dot moving, `Set it for me` shows "Adjusting"), done ("Right on target"), cannot reach
  ("As close as this screen allows. The profile will correct the rest.").
- **Buttons**: `Back`, `Skip this step` (secondary), `Continue`.

### 12. Measuring `measure` (per screen)

- **Title**: Measuring. Please leave it alone.
- **Body**: About 14 minutes left. Do not move the colorimeter or the mouse. The screen will flash colours.
- **Hero**: "214 of 506 colours" in 32 point with a progress bar and the percentage at its right.
- **Stages** under it, as a short list with the current one in `text` and the rest in `text-2`:
  "Brightness and white", "Tone from black to white", "Colours", "Saving the profile".
- **Where it is drawn**:
  - With two or more screens, this screen sits on a screen not being measured.
  - With one screen (a laptop alone), the app window turns dark, goes full screen, and shows only the progress
    line along the bottom edge in dim text, well away from the patch in the middle.
- **Behind the scenes**, never shown as words: the Windows calibration loader is paused for the run and turned
  back on afterwards, even on failure; the patch window is placed in the centre; the right correction for the
  panel type is chosen from the model data.
- **When finished**: a soft system sound, because the person may have stepped away.
- **States**:
  - Working: as above; time left updates once a minute, never jumps up by more than a minute.
  - Paused: "The colorimeter was unplugged. Plug it back in to carry on." The run restarts the current stage.
  - Error, unsteady readings: "The readings keep changing. Check nothing is shining on the screen and the
    colorimeter has not moved." Buttons `Start this screen again`, `Stop`.
  - Error, screen went dark: "The screen switched off or changed mode. Turn it back on; the program will start the
    measurement again."
- **Buttons**: `Stop` (asks "Stop measuring? This screen will be left as it was." with `Keep measuring` and
  `Stop`).

### 13. Checking the result `verify` (per screen)

- **Title**: Checking the result
- **Body**: Measuring a fresh set of colours with the new settings. About 2 minutes.
- **Working**: progress bar and "38 of 52 colours". This is the program's own check, not the calibration's,
  so it measures what the screen really shows now.
- **Error**: as in step 12.

### 14. This screen is done `screen_done` (per screen)

- **Title**: The LG 27GL850 is done
- **Verdict line**, large: "Very accurate. Colours are within what the eye can tell apart." The verdict words
  come from bands in `data/targets.toml`: Very accurate, Accurate, Good enough for everyday use, Still off.
- **The white target**, small (160), showing the final white dot.
- **Rows** (label left, value right, one plain line under each):
  - White: "6,480 K, aim 6,500 K". Under: "Very slightly warm. Not visible."
  - Brightness: "119 nits, aim 120".
  - Colour error: "0.8 on average, 1.9 at worst". Under: "Below 2 cannot be seen by most people."
  - Tone: "Matches the standard curve".
  - Colour range: "99% of the standard". Under: "Covers everything photos and websites use."
  - When matching: Matched to: "MacBook Air built-in screen".
- **Saved line**: tick and "Saved and switched on. This screen now uses its new colour profile." On Windows the
  profile is installed for the current user and set as default; on a Mac it is copied to
  `~/Library/ColorSync/Profiles` and set for this display through ColorSync. If the Windows calibration loader
  is off and turning it on needs an administrator: a box, "Windows needs permission to load the new colours at
  every start." with a button `Ask Windows for permission` showing the shield icon. Nothing asks without that press.
- **Will the monitor keep these settings?** (a section under the saved line): what the monitor was told ("The monitor was
  told to keep the settings and still shows them", or why it was not), then the plain lines of its strategy from
  `data/persist.toml` ("The kit tells the monitor to keep the settings after every change", a guided menu step, a brand's
  own program, what the computer keeps) and a `Where this comes from` disclosure that names the source of each default and
  says when it is a guess.
- **Buttons**: `Measure it again` (secondary), `Next screen: Samsung S27` or, after the last one, `Finish`
  (primary).

### 15. All done `finish`

- **Title**: All done
- **Per screen, the short form of the report** (the same `verdict::Page` as the HTML): the headline sentence, the
  accuracy score before and after out of 100 with its band word and one line on what it is made of, then one row per
  stat (label, before and after values, a tick, cross or info mark with the plain verdict), "What we did" and "What
  calibration cannot fix".
- **Rows of follow-up**, each with its own button:
  - "The report is saved on the stick." `Open the report` (opens the HTML page in the browser).
    Meta text: `reports/2026-12-01 Living Room PC/report.html`.
  - Mac only: "You can turn True Tone, Night Shift and automatic brightness back on now. True Tone will shift
    the colours a little." `Open Displays settings`.
  - "HDR was turned off for calibration." `Turn HDR back on` (only if the program turned it off).
  - OLED: "Turn screen saving features back on in the monitor's menu."
- **Undo, one tap in** (`Put things back`, a disclosure): `Restore the monitors' old settings`,
  `Remove the new colour profiles` and a text link `Something looks wrong?`. The two buttons only cover this screen's
  changes of this visit and open the undo sheet (below); nothing goes back until its button is held.
- **Buttons**: `Quit` (primary).

## 6. Matching: reference and best-screen flows

### Reference path (from "Match my screens to one I trust")

**R1. Which screen do you trust? `ref_pick`**

- **Title**: Which screen do you trust?
- **Rows**: each connected screen (as in step 5), plus "A screen not connected to this computer": "For example an
  iPad, a phone or another computer's screen."
- **Below, once a row is chosen**: "What kind of screen is it?" with choices from `data/panels.toml`
  (each a correction file): "Apple MacBook, iMac or Studio Display", "Apple screen with mini-LED (XDR)",
  "iPad or iPhone", "Ordinary LED monitor", "Wide-colour LED monitor", "OLED". Pre-chosen when the model is known
  from EDID; the person can change it.
- **Buttons**: `Back`, `Continue`.

**R2. Measure the screen you trust `ref_measure`**

- **Title**: Measure the MacBook Air screen
- **Body**: Hang the colorimeter on it, as before. This takes about 3 minutes and changes nothing on it.
- For an unconnected screen: "Show a plain white picture full screen on it, at the brightness you like. On an
  iPad: open `white.png` from this stick's Pictures folder." Then only its white and brightness are read; the
  tone is assumed standard, and the screen says so.
- **Done**: rows for White ("6,620 K, a little cooler than standard"), Brightness ("140 nits"), Tone ("Close to
  standard") and Colour range. Button `Use this as the goal`.

**R3. For each other screen**: steps 7 to 14, with the goal taken from R2. Before step 10, if a screen cannot
reach the goal, a screen **What can be matched `ref_limits`**:

- **Title**: What the Samsung S27 can match
- **Rows**, each with a tick or a cross and a plain reason:
  - White: tick, "Can match".
  - Tone: tick, "Can match".
  - Brightness: cross, "Reaches 110 nits; the MacBook is at 140. It will be set as bright as it goes."
  - Colour range: cross, "Shows fewer of the deepest greens and reds than the MacBook. Ordinary colours will look
    the same."
- **Buttons**: `Back`, `Match what is possible`.

### Best-screen path (from "Find the best screen")

**B1. Quick check of every screen `quick_check`** (once per screen)

- **Title**: Quick check of the LG 27GL850
- **Body**: About 3 minutes. Hang the colorimeter in the middle, as before.
- **Option**: tickbox "Also check evenness (moves the colorimeter to 4 corners, adds 2 minutes)". When ticked,
  the drawing shows each corner in turn with "Move it to the top left corner" and `It is there`.
- **Working**: progress and stage names: "White", "Black", "Tone", "Colours", "Corners".
- Measures white error from standard, tone curve, contrast, colour range and, if chosen, evenness.

**B2. The best screen `best_pick`**

- **Title**: The MacBook Air screen is the most accurate
- **Body**: one plain paragraph built from the measurements and the known-models data, for example: "Its white is
  within 1% of the standard and its colours cover the full standard range. Apple sets each of these screens at the
  factory." The source of any known-model claim is one tap in (`Where this comes from`), shown as the entry in
  `data/known-models.toml` with its link. A claim with no source is never shown.
- **List**: every screen in order, each with its verdict and one short reason ("White a little blue", "Brightest,
  but colours are wider than the standard").
- **Buttons**: `Use a different screen` (secondary, makes the list choosable), `Match the others to it`
  (primary). Then R3.

### The Extras screen `extras` (off the main path)

Reached with `Extras` on the welcome screen, left with `Back`; it has no step count. Every row is one extra and comes from
`data/extras.toml` (scope `start`): a bold name, one line saying what it does, a chevron. `Check my setup` and `Switch day
or night` open their panels under the list; `Check what a console or streamer sends` opens the signal check below;
`Set up a television` chooses the television goal and goes to `plug_in`; `Open a past report` appears when there is one.
At the bottom one `How colours are measured` disclosure holds the observer choice.

**Check this screen** (first row, `check_screen` in `docs/screens/`): pick the screen (rows when there are several), then
`Measure this screen`; the 87 verification patches are read on the screen as it is, nothing changed, about 3 minutes, a
progress bar with "Measuring the screen as it is now". The result is the report's short form without an after, and
`Open the report` opens the check report written to the visit's folder. No colorimeter: "The colorimeter is not plugged
in." with `Look for the colorimeter again`. A failed reading: "The check stopped before it finished." with the reason.

**Check my setup** also tells the monitor's own settings against what the kit last left (`setup_lost` in `docs/screens/`):
a warning with one line per setting that differs and `Put the monitor settings back`, the plain lines of how the monitor
keeps its settings, and for a monitor known to forget the opt-in `Put my settings back when I sign in`.

**The power test** (`Power test`, `data/extras.toml` row `power_test`, `power_test`, `power_test-lost` and `power_test_wait`
in `docs/screens/`). 1: `Read everything now` (every monitor setting, the calibration read-back, the refresh rate, the
loader and the profile are read and kept on the stick, so a restart of the computer does not lose them). 2: three plain steps
(switch the monitor off with its own button, wait ten seconds, switch it on) and two choices, "I switched the monitor off
and on" and "I restarted the computer", then `Check now`. 3: a line per setting, a tick for "Brightness is still 25. The
monitor keeps this." or a cross for "Brightness was 38 and is 80. The monitor keeps this.", and a verdict: everything held
after the save, the monitor forgot settings although it was told to keep them (with the sign-in opt-in), or it lost
settings it had not been told to keep (save, then test again). `Test again` starts over. What it learned is kept per screen.

Under the power test, **Menu-only settings, read by measuring** (`fingerprint`, `fingerprint_lost`, `fingerprint-top` in
`docs/screens/`): a `Read <name> by measuring` button per screen (and `Check <name> by measuring` once one was read), about 40
seconds with the colorimeter on the screen. Without a colorimeter the buttons are off and a line says so. The result is a
row each for colour space, automatic dimming, tone, white, brightness and small bright areas, each with one plain
sentence; a check shows only what changed ("Colour space went back to Wide gamut (native). Set it in the menu: ...").

**The signal check.** Three numbered steps. 1: `Save the grey steps for a USB stick` (a picture and a Rec. 709 video go to
`Signal check/` on the stick) and, with two or more screens, `Show them on <name>` for a screen whose output goes into a
capture device. 2: `Look for capture devices` (ffmpeg lists them, nothing is opened) and a row per device. 3: `Read the
grey steps` (one frame, in the device's own format). The result is a tick or cross line in words (video range, full range,
mixed, or not the grey steps), a line each for darkest steps run together and lightest steps run together, the size and
rate that arrive, a strip of the 16 steps as read, and `Show the numbers` (step, read, what full range would read, what
video range would read). The limit is stated: it shows what reaches the capture device, not proof of what the source sends,
and cannot show HDR.

### The card on `screen_done`

`More you can do` is one list of the same kind of rows (scope `screen` in `data/extras.toml`): Fine-tune by eye, Check
evenness, Save as a reference, Compare before and after (when installed), Numbers for Apple's Fine-Tune (a MacBook Pro or
XDR screen on a Mac), Measure HDR (an HDR screen), Make a 3D LUT (when there is a profile). A row only shows when its
condition holds.

### Extras (each one optional step)

- **Check the colorimeter `meter_check`**: only on a screen whose model has a saved reference and only when due
  (`reminders.toml`). Reads white as the screen is and compares with the reference. `Read white`, `Leave this out`.
- **Fine-tune by eye `fine_tune`** and **Check evenness `evenness`**: asked for from the card on `screen_done`, which also
  shows the PASS or FAIL verdict (only the failed checks are listed) and the line "since last time". Fine-tune: a u'v' pad, four step buttons, a wider range, a second
  viewer. Evenness: pick 3x3 or 5x5, a marked square for each point, then the colour-coded grid (tick, triangle or
  cross beside the number, never colour alone).
- **Welcome** lists screens due a check. **Which screen do you trust** also lists saved references. The observer choice
  is on the Extras screen.

### The television goal ("Set up a television", from the Extras screen)

Its own five steps replace the per-screen steps (`flow.toml`, `skip_goals`); the colorimeter and room steps stay.

- **Your TV `tv_setup`**: a search box and the library's televisions (brand, name cut at the model codes, "network control
  can be previewed" or "guided steps only"); the chosen TV's guidance card (picture mode to measure in, modes not to use,
  where the menus are, video range, computer input and 4:4:4 notes in plain words, which white-balance menus it has, a
  disclosure "facts not yet checked" and one "where this comes from"). Then **Which screen is the TV?**: the computer's
  screens (a screen the measuring tool did not match is shown but cannot be picked) and "The TV is not plugged into this
  computer". A screen whose correction is only a curve this computer applies shows the small-screen warning.
- **Patches `tv_patterns`**: "From this computer" (only with a screen picked): `Check the HDMI range`, `Check full colour
  (4:4:4)` (stripes drawn on the TV, `Crisp` or `Smeared`), the verdict in words with the TV's own menu path as the fix.
  "From a USB stick": size, `Also make the video`, `Write the patches`, the folder (`Open the folder`) and a list to step
  through with the remote.
- **White balance `tv_meter`**: the menus the TV has (2, 10 or 20 point); the step (black, then 100% down), the picture to
  show (or "the computer draws this patch"), `Previous step`, `Read it`, `Next step`, `Read every step` (computer
  patches) or `Keep reading as I turn it` (one colorimeter session stays open); then **What to turn**: an arrow and words
  for red and blue against green ("Turn red down some", "Leave green"), one for brightness against the curve, the menu
  control the step belongs to, and each read step as "right" or "colour is off by ...".
- **Network control `tv_control`** (optional): what the brand needs first, `Show what it would do` (the dry run: backup
  read, the Changes card for the processing to switch off, each change read back and put back), the settings that are
  set by the person, and the cleanup split into "The kit does it" and "You do it".
- **The TV is set up `tv_done`**: the checks in words and a tick list of what the person closes on the TV, each with how to
  tell it is off.

## 7. Things that can go wrong, on any screen

- **Putting things back `recover`**, shown at start when the last session stopped mid-way (the screen's change log
  on the stick names what was changed). Title "The last session did not finish". One block per screen lists exactly
  what goes back ("Blue gain: 47 goes back to 50") and a secondary `See what goes back`, which opens the undo sheet
  (nothing is put back before its button is held). A screen that is not connected is not touched and is offered again
  next time. A before/after look left on "how it was" is offered as going back to "how it is now". Buttons `Continue`.
- **The Changes card** (`changes_card`, a modal over any screen): shown by every job before it changes anything. Title
  "Changes", the intro, then per screen and kind of change "Setting, before to after" (a row set by measuring says so; a
  linked row says it goes back with its partners; a row the engine refuses says why). `Make these changes` (primary)
  and `Not now`. A card whose settings moved while it was open is shown again.
- **The undo sheet** (`undo_sheet`, a modal): "Put these back?" lists each row ("Colour profile: X goes back to Y"),
  says when rows are there only because they are linked, and has `Hold to put back` (primary: the button must stay
  pressed for `confirm_hold_ms`, a bar fills while it is held) and `Keep things as they are`.
- **Something looks wrong?** (`wrong_list`, a modal): the latest changes, newest first, with the time; each row has
  `How it was` / `How it is now` (shows that side on the screen), a small `Put back` (opens the undo sheet for that
  row and its linked partners) and, for a row already put back (shown struck through), `Redo` (shows its card first).
  A text link `Undo all` opens the sheet for everything of this visit on this screen; it is never a primary button.
- **Colorimeter unplugged** outside measuring: a callout under the title, "The colorimeter was unplugged. Plug it
  back in." The primary button is disabled with that reason beside it.
- **A screen unplugged**: "The Samsung S27 has gone. Plug it back in, or carry on without it." Buttons
  `Carry on without it`, `Wait for it`.
- **A step needing an administrator**: never asks silently. A box naming the step, why, and a button with the
  shield icon. The step can be skipped; the report notes it.
- **The program crashes**: on the next start, `recover` runs.
- **Writing a setting fails over DDC**: "The monitor did not accept the change. Use its own buttons instead,"
  and the screen switches to the by-hand instructions.

### The measuring screens (PR 2a)

Pressing Calibrate (or the check after it) opens the measuring screens; nothing else asks first.

- **Measured screen**: a cover drawn by the system (a plain GDI window, topmost, never focused, so graphics drivers'
  game overlays never take it for a game). It asks to stay on top every second, so the taskbar never shows over it.
  During line-up it shows the white box (30 mm true size from the EDID width) and one line below it; once the meter
  reads the box steadily, a 3 second countdown starts the run by itself. During the run the cover has a hole cut out
  around the patch (the keep-out box), so Argyll's patch shows through whichever window is on top. Argyll's own `-F`
  black window is also topmost and full-screen (seen on the ROG, `target/extras/probe/rog-during-read.png`).
- **The kit's window** moves to another screen, frameless and maximised (not full screen), black, with dim grey words:
  what is being measured, a thin progress line, "About N min left" (from data, then the run's own pace), and Stop.
- **Further screens**: plain black covers. Other programs' windows are moved off the measured screen and put back at
  the end; the pointer is kept on the window's screen until the end, Stop, or the next start.
- **One screen**: the cover is the measuring screen, with a dim track at the bottom edge and the time left above it; a
  click on the cover is Stop.
- **Something comes over the patch** (another program to the front, or anything but the colour tool at the patch's
  centre): the run stops and is taken again, up to twice, with one line saying why.
- **Panel-safe**: everything static is neutral dim grey; on self-emissive panels it creeps 3 px about once a minute.
- **Dimming readings' white surround**: the same system cover, white, with a hole the size of the patch.

## 8. The report page

Built (this section's older plan below is replaced where they differ): one HTML file per visit drawn from
`src/verdict.rs` (`Page`) by `src/report.rs`, words, limits, score and colours in `data/report.toml`. For each screen:
the goal in plain words, a one-sentence headline, the accuracy score (100 minus 10 points per unit of average delta E
2000 over the verification patches, against the goal's white, curve and the measured black and white) before and after
with a band word, then Colour accuracy, White, Shadows and mid-greys, Brightness, Black and contrast, Colour range and
Evenness (when measured), each with before and after, a verdict with a mark, one plain explanation and an inline SVG
(a line with the "can't see the difference" zone, grey steps as shown, brightness bars, the gamut chart). Percentages
only when before was outside the tolerance and after is better; "Already good before" otherwise; "Worse than before"
with the way to put it back. "What we did" comes from the change log; "What calibration cannot fix" from the readings.
"For the curious" folds the real numbers. A check without calibrating ("Check this screen" on the Extras screen, or
`check-screen`) draws the same page with only the screen as it is now. `report-demo` draws it from the owner's real
readings in `data/demo/`.

One HTML file per visit, saved on the stick under `reports/<date> <computer name>/report.html`, with no script
and no external files (fonts are the system's), so it opens anywhere and prints cleanly.

### Layout (phone first)

- One column, max width 680, side padding 16 on a phone and 32 above 600 wide. No tables: every figure is a row
  with the label on the left and the value on the right, wrapping under the label below 380 wide.
- Light and dark from `prefers-color-scheme`, the same tokens as the app.
- `<html lang="en">`, `<title>Calibration Report, Living Room PC, 1 December 2026</title>`, one `h1`, landmarks.

### Sections, top to bottom

1. **Header**: `h1` "Calibration Report"; under it the computer name, the date and who ran it (from the stick's
   settings, if set).
2. **Summary**: one line per screen: name, verdict, and "Matched to the MacBook Air screen" where matched.
3. **One section per screen** (`h2` with the model name):
   - The white target as inline SVG (160 px), final dot and goal ring.
   - Rows: White, Brightness, Colour error, Tone, Colour range, Contrast, Evenness (when checked); each with one
     plain sentence under it.
   - A small tone chart (inline SVG, full column width, 3:2): the standard curve as a thin `text-3` line, the
     measured points as dots in `accent`; axis labels "Darker" and "Lighter".
   - "What was changed": the settings written, as rows "Brightness: 70 to 52", "Red: 100 to 96"; "Colour profile
     switched on". The profile's file name and the original values are under a `<details>` "File names".
   - Anything skipped or not possible, in plain words ("Room lights were not dimmed"; "Could not reach 140 nits").
4. **Matching** (when used): which screen was the goal and why; for the best-screen path, the ranking with its
   reasons and sources.
5. **Before you leave**: the reminders from step 15 that still apply.
6. **Technical details**, closed by default (`<details>`): ArgyllCMS version, the correction file used per screen,
   the exact commands, the averages and worst-case errors per patch group, and the folder of raw readings.

### Checks for the page

- No sideways scroll at 320, 375, 466 (Duo folded) and 669 (Duo open) wide; filled the open screen.
- Every text pair meets 4.5:1 (the tokens above do).
- Prints on A4 in light colours whatever the theme.

## 9. Building it in egui

- **App shell**: `eframe` with `TopBottomPanel::top` (step strip and progress), `TopBottomPanel::bottom`
  (actions), `CentralPanel` holding a `ScrollArea` with the 640 column centred by
  `ui.vertical_centered` and `set_max_width`.
- **Screens as data**: a `Screen` enum, a flow builder that turns the chosen goal and screens into the step list
  (which gives the "Step 4 of 9" count), and the words looked up by key from `data/ui/en.toml`.
- **Theme**: one `Palette` struct for light and dark, applied to `egui::Visuals` (panel fill, widget fills,
  selection, hairline strokes, `corner_radius` 8) and switched by `ctx.set_theme`.
- **Fonts**: `FontDefinitions` with Inter (three weights as named families), JetBrains Mono, and Phosphor icons
  merged into each family; `TextStyle` sizes set from section 4.
- **Small kit of widgets**, drawn with the painter: `StepStrip`, `ChoiceRow` (64 tall, whole row clickable,
  focus ring in accent), `Row` (label, value, description), `Callout` (hairline box with icon), `Gauge`
  (band and marker), `WhiteTarget` (rings and dot with trail, xy to target-relative mapping in data),
  `Instructions` (numbered list beside an image), `PrimaryButton`, `SecondaryButton`, `TextButton`.
- **Drawings**: line drawings as SVG files in `data/pictures/`, loaded with `egui_extras` image loaders, coloured
  with the `text` token so they follow the theme.
- **The measured screen**: a second viewport (`ctx.show_viewport_deferred`) placed on that display, borderless
  full screen, for the placement circle, the "Show numbers" digits and the dark background; ArgyllCMS draws its
  own patch window above it.
- **Work off the UI thread**: instrument reads, DDC, and the ArgyllCMS processes run on worker threads and send
  messages over a channel; the UI drains it each frame and calls `request_repaint` when something arrives, so the
  loop idles otherwise.
- **Motion**: only `ctx.animate_value_with_time` for the progress bar (200 ms) and gauge marker (150 ms). Nothing
  else moves. Respect the system's reduce-motion setting by setting the duration to 0.
- **Keyboard**: Tab order follows reading order; Enter is the primary action; Escape is Back; arrow keys move
  between choice rows. Focus shows as a 2 px accent ring.
- **Scale**: egui follows the system scale; check at 100%, 150% (Windows laptops) and the Mac's Retina 2x.
- **Not yet drawn**: the Figma frames for these screens (light and dark, at 1000 x 720 and the 720 x 560
  minimum), to be made before the screens are built.
