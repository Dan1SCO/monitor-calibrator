# One calibration round over the Custom-capable picture modes:
#   1. write the gains in gains-<round>.json (and gamma-<round>.json if present) into a GI profile and import it,
#   2. switch to each mode, confirm it, measure white/greys/primaries with the i1Display Pro,
#   3. solve the next gains toward D65 and write gains-<round+1>.json, and a summary line per mode.
# The base profile is the last known-good import (gi-profiles-optimised.txt) so nothing else changes.
param([int]$Round, [double]$GainExp = 2.0)
$d = $PSScriptRoot; $t = Split-Path $d
. "$t\gi.ps1"
$base = "$t\gi-profiles-optimised.txt"
$gainsFile = "$d\gains-$Round.json"; $gammaFile = "$d\gamma-$Round.json"
$gains = Get-Content $gainsFile -Raw | ConvertFrom-Json
$gammaArg = if (Test-Path $gammaFile) { $gammaFile } else { "$d\gamma-none.json" }
if (-not (Test-Path "$d\gamma-none.json")) { '{}' | Set-Content "$d\gamma-none.json" }
$profile = "$d\gi-profile-round-$Round.txt"
& jq -j -c --slurpfile gains $gainsFile --slurpfile gamma $gammaArg -f "$d\set-gains.jq" $base | Set-Content -NoNewline $profile
& "$t\import-profile.ps1" -File $profile | Write-Host

function Switch-Mode([int]$idx) {
    for ($k = 0; $k -lt 3; $k++) { [void](Set-ComboIndex 'ModeCombobox' $idx); Start-Sleep -Seconds (3 + 2 * $k); if ((Get-ComboIndex 'ModeCombobox') -eq $idx) { return $true } }
    $false
}
. "$d\cal-lib.ps1"
$next = [ordered]@{}; $summary = New-Object System.Collections.Generic.List[string]
[void][W]::SetForegroundWindow((Get-WinHandle))
foreach ($p in $gains.PSObject.Properties) {
    $mode = $p.Name; [double[]]$g = $p.Value
    if (-not (Switch-Mode ([array]::IndexOf($Modes, $mode)))) { $summary.Add("$mode : could not switch"); continue }
    Start-Sleep -Seconds 2
    $mb = "$d\r$Round-$($mode -replace '[^A-Za-z]', '')"
    & "$d\measure.ps1" -Patches "$d\quick.ti1" -Out $mb
    $ref = $null
    if ($mode -in 'FPS', 'Black-White' -and (Test-Path "$d\r$Round-Racing.ti3")) { $ref = Read-Ti3 "$d\r$Round-Racing" }
    $r = Get-WhiteSolve (Read-Ti3 $mb) $g $GainExp $ref
    $next[$mode] = $r.Next
    $line = "{0,-13} gains {1}/{2}/{3}  white {4:N0} cd/m2  xy {5:N4},{6:N4}  du'v' {7:N4}  gamma {8:N2}  -> next {9}" -f $mode, $g[0], $g[1], $g[2], $r.Lum, $r.X, $r.Y, $r.Duv, $r.Gamma, ($r.Next -join '/')
    $summary.Add($line); Write-Host $line
}
$next | ConvertTo-Json -Compress | Set-Content "$d\gains-$($Round + 1).json"
$summary | Set-Content "$d\round-$Round.txt"
