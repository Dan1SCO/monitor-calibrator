# Dark-room calibration of the sRGB picture mode (PS5 and games): D65 white, BT.1886 (= pure 2.4 on OLED black) via
# a video-card calibration curve (VCGT) and a matrix/shaper profile, measured with the i1Display Pro + QD-OLED CCSS.
# Monitor stays in sRGB mode at Brightness 30 (about 120 cd/m2). Output: x50-srgb-bt1886.cal and .icm in this folder.
param([string]$Name = 'x50-srgb-bt1886', [string]$Quality = 'm')
$d = $PSScriptRoot
$ccss = "$d\ced190579d103b5f0f4df6d25ad9f0f5.ccss"
$env:ARGYLL_NOT_INTERACTIVE = '1'
# -m: don't adjust monitor controls; -w: D65; -G2.4 -f0: BT.1886 on a zero black; -o: also write a profile.
# Every argument is quoted: unquoted, PowerShell splits '-G2.4' into '-G2' and '.4' (that ran a gamma 2.0 calibration
# named '.4.cal' on 2026-11-30). -o takes the profile name glued to it; the last argument is the output base name.
$argv = @('-v', '-d1', '-c1', '-X', $ccss, '-Iw', '-P', '0.5,0.5,1.5', '-m', '-w', '0.3127,0.3290', '-G', '2.4', '-f', '0', "-q$Quality", '-o', "$d\$Name.icm", "$d\$Name")
"`n`n`n`n`n`n" | & dispcal @argv *>&1 | Set-Content "$d\$Name.dispcal.log"
if (-not (Test-Path "$d\$Name.icm")) { throw "dispcal wrote no profile; see $d\$Name.dispcal.log" }
Get-Content "$d\$Name.dispcal.log" -Tail 25
