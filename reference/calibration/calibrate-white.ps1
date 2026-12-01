# Calibrate the current picture mode's white point to D65 with the monitor's RGB gains (DDC 0x16/0x18/0x1A),
# measuring with the i1Display Pro. The gains are tracked here, never read back: in locked modes (sRGB) the monitor
# answers 100 to every read while it uses the written value (measured 2026-11-30). Each step solves the relative
# channel scale still needed from the primaries measured at the current gains, then moves each gain by that scale
# through an assumed power response, so it converges whatever the true response is.
# Usage: calibrate-white.ps1 -Tag <name> [-Start "100,100,100"] [-MaxIter 5] [-Tolerance 0.0012]
param([string]$Tag, [string]$Start = '100,100,100', [int]$MaxIter = 5, [double]$Tolerance = 0.0012, [double]$GainExp = 2.0)
$d = $PSScriptRoot; $ddc = Join-Path (Split-Path $d) 'ddc.ps1'
function Set-Gains($g) { [void](pwsh -NoProfile -File $ddc -NoCaps -Codes '16' -Set ("16={0},18={1},1A={2}" -f $g[0], $g[1], $g[2])); Start-Sleep -Milliseconds 800 }
function Read-Ti3($base) {
    $lines = Get-Content "$base.ti3"
    $abs = [double](($lines | Select-String 'LUMINANCE_XYZ_CDM2 "([\d.]+) ([\d.]+) ([\d.]+)"').Matches[0].Groups[2].Value) / 100
    $fmt = ($lines[($lines.IndexOf('BEGIN_DATA_FORMAT') + 1)]).Trim() -split '\s+'
    $s = $lines.IndexOf('BEGIN_DATA') + 1; $e = $lines.IndexOf('END_DATA') - 1; $h = @{}
    foreach ($l in $lines[$s..$e]) {
        $v = $l.Trim() -split '\s+'; $o = @{}; for ($i = 0; $i -lt $fmt.Count; $i++) { $o[$fmt[$i]] = [double]$v[$i] }
        $h["$($o.RGB_R),$($o.RGB_G),$($o.RGB_B)"] = [double[]]@(($o.XYZ_X * $abs), ($o.XYZ_Y * $abs), ($o.XYZ_Z * $abs))
    }
    $h
}
function Get-Uv($X) { $den = $X[0] + 15 * $X[1] + 3 * $X[2]; @((4 * $X[0] / $den), (9 * $X[1] / $den)) }
function Solve3([double[][]]$m, [double[]]$b) {
    $det = { param([double[][]]$a) $a[0][0] * ($a[1][1] * $a[2][2] - $a[1][2] * $a[2][1]) - $a[0][1] * ($a[1][0] * $a[2][2] - $a[1][2] * $a[2][0]) + $a[0][2] * ($a[1][0] * $a[2][1] - $a[1][1] * $a[2][0]) }
    $D = & $det $m
    foreach ($c in 0..2) {
        [double[][]]$mc = @([double[]]$m[0].Clone(), [double[]]$m[1].Clone(), [double[]]$m[2].Clone())
        for ($r = 0; $r -lt 3; $r++) { $mc[$r][$c] = $b[$r] }
        (& $det $mc) / $D
    }
}
$d65uv = @(0.1978, 0.4683)
[double[]]$g = $Start.Split(',') | ForEach-Object { [double]$_ }
Set-Gains $g
$log = New-Object System.Collections.Generic.List[string]
for ($it = 0; $it -le $MaxIter; $it++) {
    $base = Join-Path $d "$Tag-white-$it"
    & (Join-Path $d 'measure.ps1') -Patches (Join-Path $d 'quick.ti1') -Out $base
    $m = Read-Ti3 $base
    $W = $m['100,100,100']; $uv = Get-Uv $W
    $err = [math]::Sqrt([math]::Pow($uv[0] - $d65uv[0], 2) + [math]::Pow($uv[1] - $d65uv[1], 2))
    $line = "iter {0}: gains {1}/{2}/{3}  white {4:N1} cd/m2  u'v' {5:N4},{6:N4}  du'v' {7:N4}" -f $it, $g[0], $g[1], $g[2], $W[1], $uv[0], $uv[1], $err
    $log.Add($line); Write-Host $line
    if ($err -le $Tolerance -or $it -eq $MaxIter) { break }
    $P = @($m['100,0,0'], $m['0,100,0'], $m['0,0,100'])
    [double[][]]$M = @([double[]]@($P[0][0], $P[1][0], $P[2][0]), [double[]]@($P[0][1], $P[1][1], $P[2][1]), [double[]]@($P[0][2], $P[1][2], $P[2][2]))
    # Relative channel scales that make R+G+B land on D65 with the current white's luminance
    $s = Solve3 $M ([double[]]@((0.95047 * $W[1]), $W[1], (1.08883 * $W[1])))
    # Never raise a channel above 100: rescale so the largest new gain fits
    $cand = for ($c = 0; $c -lt 3; $c++) { $g[$c] * [math]::Pow([math]::Max($s[$c], 0.01), 1 / $GainExp) }
    $mx = ($cand | Measure-Object -Maximum).Maximum
    $sc = if ($mx -gt 100) { 100 / $mx } else { 1 }
    $g = [double[]]($cand | ForEach-Object { [math]::Max(0, [math]::Min(100, [math]::Round($_ * $sc))) })
    Set-Gains $g
}
$log.Add("final gains: $($g -join '/')")
$log | Set-Content (Join-Path $d "$Tag-white.log")
Write-Host "final gains: $($g -join '/')"
