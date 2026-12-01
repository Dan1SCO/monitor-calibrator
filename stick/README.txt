MONITOR CALIBRATOR
==================

Plug in the colorimeter (X-Rite i1Display Pro or Calibrite ColorChecker Display Pro), then open the program on this
stick. It walks you through calibrating the monitors of the computer you are at. It never needs a password.

ON WINDOWS
  1. Plug in the colorimeter.
  2. Double-click monitor-calibrator.exe.
  3. If Windows says "Windows protected your PC", choose More info, then Run anyway. (The program is not signed.)
  4. Choose Portable mode (run straight from the stick) or Install on this computer (adds a Start Menu shortcut and
     local data so it works without the stick).
  5. Press Calibrate and follow the steps. Your old settings are saved first; the last screen has an Undo.

ON A MAC
  1. Plug in the colorimeter.
  2. Double-click "Monitor Calibrator" on the stick. The first time, macOS may block it: see OPEN-ON-MAC.txt.
  3. Choose Portable mode or Install on this computer (copies Monitor Calibrator.app into ~/Applications).
  4. Press Calibrate and follow the steps.

ON LINUX
  1. Plug in the colorimeter.
  2. Double-click "Monitor Calibrator.desktop" (or run ./monitor-calibrator / ./open-on-linux.sh).
  3. Choose Portable mode or Install on this computer (adds an application launcher and ~/.local/bin/monitor-calibrator).
  4. Press Calibrate and follow the steps.

THE MAIN PATH AND THE EXTRAS
  Calibrate is the one big button. It asks what you want (accurate, match a screen you trust, or find the best screen),
  which screens, and then does the rest. Nothing else is needed.
  Extras is the other button on the first screen. It holds the things you only sometimes want:
    - Check my setup: is each screen's calibration still switched on, and put it back if not.
    - Switch day or night: a screen's day and night calibrations.
    - Check what a console or streamer sends: see "SIGNAL CHECK" below.
    - Set up a television: patterns, the colorimeter's live arrows, and the TV's own menus.
    - How colours are measured: the observer (leave it as it is unless you know why).
  After a screen is calibrated, its "done" screen has a short list of more things for that screen: fine-tune by eye,
  check evenness, save it as a reference to match other screens to, compare before and after, Apple's Fine-Tune numbers,
  measure HDR, and make a 3D LUT. Each is one optional step.

SIGNAL CHECK (a USB capture device)
  Plug a USB capture device (for example an "HDMI to USB grabber") into this computer and connect the console, streamer
  or other computer to it. In Extras, choose "Check what a console or streamer sends".
    1. Show the grey steps. The folder "Signal check" on this stick has a picture and a video of them: open either one
       full screen on the console or the other computer. With two screens on this computer, the program can also show the
       steps on one of them.
    2. Look for capture devices and pick yours, then Read the grey steps.
  It says whether blacks and whites arrive intact (video range or full range, and whether the darkest or lightest steps
  run together), and what size and frame rate arrive. It shows what reaches the capture device; a capture device can
  change the range itself, and it cannot show HDR. Turn HDR off on the source for this check.
  Windows uses the ffmpeg in tools/win. On a Mac, install ffmpeg once with Homebrew (brew install ffmpeg); the first time
  a capture device is read, macOS asks to allow camera access: choose Allow.

BEFORE YOU START
  - Turn off HDR (Windows) and True Tone, Night Shift and Automatically adjust brightness (Mac) while measuring.
  - Let the monitor warm up (the program times it).
  - Keep the room lit the way the screen is normally used, and keep light off the screen itself.

WHERE THINGS ARE
  data/          what the program knows: monitors, targets, texts, extras. Plain text, so you can fix or add a monitor.
  tools/         the ArgyllCMS colour tools (free software, AGPL v3; see tools/ARGYLL-NOTICE.txt) and, on Windows, ffmpeg
                 (free software, GPL v3; see tools/FFMPEG-NOTICE.txt)
  Signal check/  the grey steps picture and video for the signal check
  Displays/      one folder per screen, named after it (for example "MSI X50"):
                   Profiles/  the colour profiles, named like "MSI X50 · Dark room · 2026-12-01.icm"; older ones are kept
                   Backups/   the settings saved before each change, and the change log that Undo reads
                   Reports/   one page per visit, named like "2026-12-01 Dark room.html" (open it on a phone)
                   Work/      the measurements and run log of each run
                 Displays/References/ holds the references you saved, which work on any computer.

The program only changes standard monitor settings that the monitor itself lists (brightness, contrast, colour
preset, RGB gains, gamma). It never writes the manufacturer codes that can lock a monitor's menu. It never sends
anything to a television or any other device on the network unless you are in the television steps and a future
version has been given permission to; this version only shows what it would send.
