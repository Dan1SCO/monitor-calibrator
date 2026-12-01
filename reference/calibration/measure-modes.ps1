# Switch to each listed picture mode in Gaming Intelligence (confirming the switch) and measure a patch set there.
# Usage: measure-modes.ps1 -Jobs @(@{Mode='Eco';Patches='quick.ti1';Out='final-Eco'}, ...)  (paths relative to this folder)
param([object[]]$Jobs)
$d = $PSScriptRoot; $t = Split-Path $d
. "$t\gi.ps1"
function Switch-Mode([int]$idx) {
    for ($k = 0; $k -lt 3; $k++) { [void](Set-ComboIndex 'ModeCombobox' $idx); Start-Sleep -Seconds (3 + 2 * $k); if ((Get-ComboIndex 'ModeCombobox') -eq $idx) { return $true } }
    $false
}
[void][W]::SetForegroundWindow((Get-WinHandle))
foreach ($j in $Jobs) {
    if (-not (Switch-Mode ([array]::IndexOf($Modes, $j.Mode)))) { Write-Host "$($j.Mode): could not switch"; continue }
    Start-Sleep -Seconds 3
    Write-Host "$($j.Mode): measuring $($j.Patches) -> $($j.Out)"
    & "$d\measure.ps1" -Patches "$d\$($j.Patches)" -Out "$d\$($j.Out)"
    Write-Host "$($j.Mode): done"
}
