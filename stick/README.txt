MONITOR CALIBRATOR
==================

Plug in the colorimeter (X-Rite i1Display Pro or Calibrite ColorChecker Display Pro), then open the program on this
stick. It walks you through calibrating the monitors of the computer you are at. It never needs a password.

ON WINDOWS
  1. Plug in the colorimeter.
  2. Double-click monitor-calibrator.exe.
  3. If Windows says "Windows protected your PC", choose More info, then Run anyway. (The program is not signed.)
  4. Follow the steps. Your old settings are saved first; the last screen has an Undo.

ON A MAC
  1. Plug in the colorimeter.
  2. Open "Monitor Calibrator" on the stick. The first time, macOS blocks it: see OPEN-ON-MAC.txt.
  3. Follow the steps.

BEFORE YOU START
  - Turn off HDR (Windows) and True Tone, Night Shift and Automatically adjust brightness (Mac) while measuring.
  - Let the monitor warm up (the program times it).
  - Keep the room lit the way the screen is normally used, and keep light off the screen itself.

WHERE THINGS ARE
  data/      what the program knows: monitors, targets, texts. Plain text, so you can fix or add a monitor.
  tools/     the ArgyllCMS colour tools (free software, AGPL v3; see tools/ARGYLL-NOTICE.txt)
  results/   one folder per monitor and run: report.html (open it on a phone), the colour profile, a backup of the
             old settings, and the run log

The program only changes standard monitor settings that the monitor itself lists (brightness, contrast, colour
preset, RGB gains, gamma). It never writes the manufacturer codes that can lock a monitor's menu.
