# Summarise one dispread measurement against a reference colour space.
# Usage: analyse.ps1 -Meas <basename of measured .ti3> -Ref <profile in Argyll's ref folder, e.g. sRGB.icm> [-Label text]
# Prints white luminance, white xy, CCT and delta from D65, black level, gamma per grey step and average, then
# colverify's CIEDE2000 summary (readings normalised to their white Y, so a white-point error still counts).
param([string]$Meas, [string]$Ref = 'sRGB.icm', [string]$Label = '')
$argyll = 'C:\Users\Will\AppData\Local\Microsoft\WinGet\Packages\GraemeGill.ArgyllCMS_Microsoft.Winget.Source_8wekyb3d8bbwe\Argyll_V3.5.0'
$dir = Split-Path $Meas
$refBase = Join-Path $dir ("ref-" + [IO.Path]::GetFileNameWithoutExtension($Ref) + "-" + (Split-Path $Meas -Leaf))
Copy-Item "$Meas.ti1" "$refBase.ti1" -Force -ErrorAction SilentlyContinue
if (-not (Test-Path "$refBase.ti1")) { Copy-Item (Join-Path $dir 'verify-srgb.ti1') "$refBase.ti1" -Force }
& fakeread "$argyll\ref\$Ref" $refBase *> $null

# Parse the measured .ti3 (CGATS): RGB_R RGB_G RGB_B XYZ_X XYZ_Y XYZ_Z
$lines = Get-Content "$Meas.ti3"
$fmt = ($lines[($lines.IndexOf('BEGIN_DATA_FORMAT') + 1)]).Trim() -split '\s+'
$s = $lines.IndexOf('BEGIN_DATA') + 1; $e = $lines.IndexOf('END_DATA') - 1
$rows = foreach ($l in $lines[$s..$e]) { $v = $l.Trim() -split '\s+'; $o = @{}; for ($i = 0; $i -lt $fmt.Count; $i++) { $o[$fmt[$i]] = [double]$v[$i] }; [pscustomobject]$o }
function Find-Rgb($r, $g, $b) { $rows | Where-Object { [math]::Abs($_.RGB_R - $r) -lt 0.01 -and [math]::Abs($_.RGB_G - $g) -lt 0.01 -and [math]::Abs($_.RGB_B - $b) -lt 0.01 } | Select-Object -First 1 }
$w = Find-Rgb 100 100 100; $k = Find-Rgb 0 0 0
$sum = $w.XYZ_X + $w.XYZ_Y + $w.XYZ_Z; $x = $w.XYZ_X / $sum; $y = $w.XYZ_Y / $sum
# McCamy CCT; Duv-free delta from D65 in u'v'
$n = ($x - 0.3320) / (0.1858 - $y); $cct = 449 * [math]::Pow($n, 3) + 3525 * $n * $n + 6823.3 * $n + 5520.33
$u = 4 * $x / (-2 * $x + 12 * $y + 3); $vv = 9 * $y / (-2 * $x + 12 * $y + 3)
$u65 = 0.1978; $v65 = 0.4683; $duv = [math]::Sqrt([math]::Pow($u - $u65, 2) + [math]::Pow($vv - $v65, 2))
"== $Label  ($([IO.Path]::GetFileName($Meas)))"
"white: {0:N1} cd/m2  xy {1:N4},{2:N4}  CCT {3:N0} K  du'v' from D65 {4:N4}  black {5:N3} cd/m2" -f $w.XYZ_Y, $x, $y, $cct, $duv, $k.XYZ_Y
$gs = foreach ($p in 10, 20, 30, 40, 50, 60, 70, 80, 90) { $r = Find-Rgb $p $p $p; if ($r) { $yr = ($r.XYZ_Y - $k.XYZ_Y) / ($w.XYZ_Y - $k.XYZ_Y); [math]::Log($yr) / [math]::Log($p / 100) } }
"gamma per step (10..90%): " + (($gs | ForEach-Object { '{0:N2}' -f $_ }) -join ' ') + ("   average {0:N2}" -f (($gs | Measure-Object -Average).Average))
$cv = & colverify -v2 -n -k "$refBase.ti3" "$Meas.ti3" 2>&1
$cv | Select-String -Pattern 'Total errors|average|maximum|Worst|95%' | ForEach-Object { '  ' + $_.Line.Trim() }
$cv | Set-Content "$Meas.colverify.txt"
