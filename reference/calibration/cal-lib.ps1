# Shared calibration maths. Dot-source.
function Read-Ti3($b) {   # absolute XYZ (cd/m2) per "R,G,B" key from an ArgyllCMS .ti3
    $lines = Get-Content "$b.ti3"
    $abs = [double](($lines | Select-String 'LUMINANCE_XYZ_CDM2 "([\d.]+) ([\d.]+) ([\d.]+)"').Matches[0].Groups[2].Value) / 100
    $fmt = ($lines[($lines.IndexOf('BEGIN_DATA_FORMAT') + 1)]).Trim() -split '\s+'
    $s = $lines.IndexOf('BEGIN_DATA') + 1; $e = $lines.IndexOf('END_DATA') - 1; $h = @{}
    foreach ($l in $lines[$s..$e]) {
        $v = $l.Trim() -split '\s+'; $o = @{}; for ($i = 0; $i -lt $fmt.Count; $i++) { $o[$fmt[$i]] = [double]$v[$i] }
        $h["$($o.RGB_R),$($o.RGB_G),$($o.RGB_B)"] = [double[]]@(($o.XYZ_X * $abs), ($o.XYZ_Y * $abs), ($o.XYZ_Z * $abs))
    }
    $h
}
function Inv3([double[]]$a) {   # 3x3 row-major inverse; one element per statement (',' binds tighter than '/')
    $det = $a[0] * ($a[4] * $a[8] - $a[5] * $a[7]) - $a[1] * ($a[3] * $a[8] - $a[5] * $a[6]) + $a[2] * ($a[3] * $a[7] - $a[4] * $a[6])
    $c = [double[]]::new(9)
    $c[0] = ($a[4] * $a[8] - $a[5] * $a[7]) / $det; $c[1] = ($a[2] * $a[7] - $a[1] * $a[8]) / $det; $c[2] = ($a[1] * $a[5] - $a[2] * $a[4]) / $det
    $c[3] = ($a[5] * $a[6] - $a[3] * $a[8]) / $det; $c[4] = ($a[0] * $a[8] - $a[2] * $a[6]) / $det; $c[5] = ($a[2] * $a[3] - $a[0] * $a[5]) / $det
    $c[6] = ($a[3] * $a[7] - $a[4] * $a[6]) / $det; $c[7] = ($a[1] * $a[6] - $a[0] * $a[7]) / $det; $c[8] = ($a[0] * $a[4] - $a[1] * $a[3]) / $det
    , $c
}
# Summary and next gains for one measured mode. $g = current gains [r,g,b].
# $refM: a measurement from an additive mode, whose primaries stand in for modes that remap colour (FPS's six-axis,
# Black-White's greys), where R+G+B no longer adds up to white. Its primaries are scaled to this mode's white level.
function Get-WhiteSolve($m, [double[]]$g, [double]$GainExp = 2.0, $refM = $null) {
    $W = $m['100,100,100']; $K = $m['0,0,0']
    $P = @($m['100,0,0'], $m['0,100,0'], $m['0,0,100'])
    if ($refM) {
        $f = $W[1] / $refM['100,100,100'][1]
        # (loop variable must not be $k: PowerShell names ignore case and $K is the black level)
        $P = foreach ($key in '100,0,0', '0,100,0', '0,0,100') { , [double[]]@(($refM[$key][0] * $f), ($refM[$key][1] * $f), ($refM[$key][2] * $f)) }
    }
    $den = $W[0] + 15 * $W[1] + 3 * $W[2]; $u = 4 * $W[0] / $den; $v = 9 * $W[1] / $den
    $duv = [math]::Sqrt([math]::Pow($u - 0.1978, 2) + [math]::Pow($v - 0.4683, 2))
    $x = $W[0] / ($W[0] + $W[1] + $W[2]); $y = $W[1] / ($W[0] + $W[1] + $W[2])
    $gs = foreach ($q in 10, 20, 30, 40, 50, 60, 70, 80, 90) { $r = $m["$q,$q,$q"]; [math]::Log(($r[1] - $K[1]) / ($W[1] - $K[1])) / [math]::Log($q / 100) }
    $inv = Inv3 ([double[]]@($P[0][0], $P[1][0], $P[2][0], $P[0][1], $P[1][1], $P[2][1], $P[0][2], $P[1][2], $P[2][2]))
    # Channel scale = (primaries' mix for D65) / (primaries' mix for the measured white): driven by the white error, so
    # the primaries not adding up exactly to white (correction-file and measurement error) cancels out.
    $tgt = [double[]]@((0.95047 * $W[1]), $W[1], (1.08883 * $W[1]))
    $s = for ($r = 0; $r -lt 3; $r++) {
        ($inv[3 * $r] * $tgt[0] + $inv[3 * $r + 1] * $tgt[1] + $inv[3 * $r + 2] * $tgt[2]) / ($inv[3 * $r] * $W[0] + $inv[3 * $r + 1] * $W[1] + $inv[3 * $r + 2] * $W[2])
    }
    $cand = for ($c = 0; $c -lt 3; $c++) { $g[$c] * [math]::Pow([math]::Max($s[$c], 0.01), 1 / $GainExp) }
    $mx = ($cand | Measure-Object -Maximum).Maximum; $sc = if ($mx -gt 100) { 100 / $mx } else { 1 }
    [pscustomobject]@{
        Lum = $W[1]; X = $x; Y = $y; Duv = $duv; Gamma = ($gs | Measure-Object -Average).Average
        Next = [int[]]@($cand | ForEach-Object { [int][math]::Max(0, [math]::Min(100, [math]::Round($_ * $sc))) })
    }
}
