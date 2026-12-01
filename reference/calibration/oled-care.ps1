# Switch the MSI OLED Care dimming detections off for measuring, and back on afterwards.
# Static Screen, Logo and Taskbar Detection dim still bright areas, and an Argyll patch window is one:
# with them on, white drifted 5.8 dE during a 100-patch verify on 2026-11-30.
# Uses msimon (MSI's MonitorControlLibrary, read back from the monitor): Gaming Intelligence's toggles showed Off
# while the monitor still read 1. This X50 (fw 022) has no Multi Icon Detection (reads '?', set is refused).
# Usage: oled-care.ps1 -State Off   (before calibrating)   oled-care.ps1 -State On   (after)
param([ValidateSet('On', 'Off')][string]$State)
$v = if ($State -eq 'On') { 1 } else { 0 }
& "$(Split-Path $PSScriptRoot)\msimon\msimon.exe" set "StaticScreenDetection=$v" "MultiLogoDetection=$v" "TaskbarDetection=$v"
