# Probe one DDC/VCP code on the ROG PG27AQN (\\.\DISPLAY2, Argyll display 2) with the colorimeter as the judge:
# read the current value, write the test value, read back, measure probe.ti1, restore the original, read back.
# Usage: probe.ps1 -Code 2E -Value 0 [-Keep]   (-Keep leaves the test value in place)
param([string]$Code, [int]$Value, [switch]$Keep, [int]$Settle = 3)
$m = 'C:\Users\Will\Documents\msi-monitor-tools'; $d = $PSScriptRoot
$ccss = "$m\pg27aqn\ccss\ASUSTek_COMPUTER_INC_ROG_PG27AQN_sRGBmode__i1_Pro_2__a4b79ca9.ccss"
function Read-Vcp { $o = & "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes $Code | Select-String "^$($Code.ToUpper()):" | Select-Object -First 1; if ($o -and $o.Line -match 'cur=(\d+)') { [int]$Matches[1] } else { $null } }
$orig = Read-Vcp
& "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes $Code -Set "$Code=$Value" | Out-Null
Start-Sleep -Seconds $Settle
$now = Read-Vcp
$name = "p-$Code-$Value"
& "$m\calibration\measure.ps1" -Patches "$d\probe.ti1" -Out "$d\$name" -Ccss $ccss -Display 2
if (-not $Keep) { & "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes $Code -Set "$Code=$orig" | Out-Null; Start-Sleep -Seconds $Settle }
$after = Read-Vcp
$t = Get-Content "$d\$name.ti3"; $abs = ($t | Select-String 'LUMINANCE_XYZ_CDM2').Line -replace '.*"(.*)".*', '$1'
$Ywhite = [double]($abs -split ' ')[1]
$i = [array]::IndexOf($t, 'BEGIN_DATA'); $rows = @{}
foreach ($line in $t[($i + 1)..($i + 8)]) { $f = $line -split '\s+' | Where-Object { $_ }; $rows[$f[0]] = $f }
function XY($id) { $f = $rows["$id"]; $X = [double]$f[4]; $Y = [double]$f[5]; $Z = [double]$f[6]; $s = $X + $Y + $Z; if ($s -le 0) { return 'n/a' }; '{0:N4},{1:N4}' -f ($X / $s), ($Y / $s) }
$g = { param($id, $v) $y = [double]$rows["$id"][5] / 100; if ($y -le 0) { 'n/a' } else { '{0:N2}' -f ([math]::Log($y) / [math]::Log($v)) } }
"0x$Code : was $orig, wrote $Value, read $now, restored to $after"
"  white {0:N1} cd/m2 xy {1}   black {2:N3} cd/m2   gamma@20% {3} @50% {4} @80% {5}" -f $Ywhite, (XY 1), ([double]$rows['2'][5] / 100 * $Ywhite), (& $g 3 0.2), (& $g 4 0.5), (& $g 5 0.8)
"  red {0}  green {1}  blue {2}" -f (XY 6), (XY 7), (XY 8)

