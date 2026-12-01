# Calibrate the ROG PG27AQN (Argyll display 2) to the same targets as the MSI X50: D65 white, gamma 2.4 with BT.1886
# for its real black (-G 2.4 -f 0), 127.6 cd/m2 = the MSI's measured white at 480 Hz (pushfps-tests\A0-direct-480).
# Monitor (after a factory reset on 2026-12-01): GameVisual Racing, Display Color Space sRGB, Variable Backlight Off
# (OSD); over DDC: User preset 0x14=0x0B, gains 0x16/18/1A = 100/97/94, brightness 0x10=104, gamma step 0x72=0x8C00
# (2.4), saturation 0x8A=100. Colorimeter correction: the PG27AQN sRGB-mode CCSS.
# The Windows calibration loader is paused for the run so it cannot reload an old curve over dispcal's test curves;
# if the run is killed, re-enable it with calibration\enable-cal-loader.ps1.
param([string]$Name = 'pg27aqn-srgb-bt1886', [string]$Quality = 'm')
$d = $PSScriptRoot
$ccss = "$d\ccss\ASUSTek_COMPUTER_INC_ROG_PG27AQN_sRGBmode__i1_Pro_2__a4b79ca9.ccss"
Add-Type -Namespace Wcs -Name Api3 -MemberDefinition '[DllImport("mscms.dll")] public static extern bool WcsSetCalibrationManagementState(bool on);'
[void][Wcs.Api3]::WcsSetCalibrationManagementState($false)
try {
    $env:ARGYLL_NOT_INTERACTIVE = '1'
    $argv = @('-v', '-d2', '-c1', '-X', $ccss, '-Iw', '-P', '0.5,0.5,1.5', '-m', '-w', '0.3127,0.3290', '-b', '127.6', '-G', '2.4', '-f', '0', "-q$Quality", '-o', "$d\$Name.icm", "$d\$Name")
    "`n`n`n`n`n`n" | & dispcal @argv *>&1 | Where-Object { $_ -notmatch '^patch' } | Set-Content "$d\$Name.dispcal.log"
} finally { [void][Wcs.Api3]::WcsSetCalibrationManagementState($true) }
if (-not (Test-Path "$d\$Name.icm")) { throw "dispcal wrote no profile; see $d\$Name.dispcal.log" }
& dispwin -d2 -I "$d\$Name.icm" 2>&1
& dispwin -d2 -V "$d\$Name.cal" 2>&1
Get-Content "$d\$Name.dispcal.log" | Select-String 'error|drift|Written|Created|brightness' | Select-Object -Last 10
