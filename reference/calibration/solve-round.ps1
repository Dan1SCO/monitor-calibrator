# Solve next gains from an existing round's measurements (r<round>-<Mode>.ti3) without measuring again.
param([int]$Round)
$d = $PSScriptRoot; . "$d\cal-lib.ps1"
$gains = Get-Content "$d\gains-$Round.json" -Raw | ConvertFrom-Json
$next = [ordered]@{}; $out = New-Object System.Collections.Generic.List[string]
foreach ($p in $gains.PSObject.Properties) {
    $f = "$d\r$Round-$($p.Name -replace '[^A-Za-z]', '')"
    if (-not (Test-Path "$f.ti3")) { $out.Add("$($p.Name): no measurement"); $next[$p.Name] = $p.Value; continue }
    $ref = $null
    if ($p.Name -in 'FPS', 'Black-White' -and (Test-Path "$d\r$Round-Racing.ti3")) { $ref = Read-Ti3 "$d\r$Round-Racing" }
    $r = Get-WhiteSolve (Read-Ti3 $f) ([double[]]$p.Value) 2.0 $ref
    $next[$p.Name] = $r.Next
    $out.Add(("{0,-13} gains {1}  white {2:N0} cd/m2  xy {3:N4},{4:N4}  du'v' {5:N4}  gamma {6:N2}  -> next {7}" -f $p.Name, ($p.Value -join '/'), $r.Lum, $r.X, $r.Y, $r.Duv, $r.Gamma, ($r.Next -join '/')))
}
$next | ConvertTo-Json -Compress | Set-Content "$d\gains-$($Round + 1).json"
$out | Set-Content "$d\round-$Round.txt"; $out
