# Read every picture mode's values in Gaming Intelligence (switches modes, ends on the mode given by -EndOn).
param([string]$Out, [string]$EndOn = 'sRGB')
. "$PSScriptRoot\gi.ps1"
[void][W]::SetForegroundWindow((Get-WinHandle))
$rows = foreach ($mi in 0..($Modes.Count - 1)) {
    $m = $Modes[$mi]
    [void](Set-ComboIndex 'ModeCombobox' $mi)
    Start-Sleep -Seconds 2
    $now = Get-ComboIndex 'ModeCombobox'
    $ct = Get-ComboIndex 'ColorTemperatureCombobox'
    $ctEl = Find-Id 'ColorTemperatureCombobox'
    $s = Get-SliderState
    $ddc = Get-Ddc
    $o = [ordered]@{ Mode = $m; ModeReadBack = $Modes[$now] }
    foreach ($x in $s) { $o[$x.Name] = "$($x.Value)$(if (-not $x.Enabled) { ' (greyed)' })" }
    $o['Colour Temperature'] = "$($ColourTemps[$ct])$(if (-not $ctEl.Current.IsEnabled) { ' (greyed)' })"
    $o['Gamma'] = Get-Val 'GammaCombobox'
    $o['Image Enhancement'] = Get-Val 'ImageEnhancementCombobox'
    $o['Low Blue Light'] = Get-Val 'LowBlueCbx'
    $o['AI Vision'] = Get-Val 'AIVisionCbx'
    $o['DDC'] = (($ddc | Select-String '^(10|12|14|16|18|1A|87|D6):') -join '; ')
    [pscustomobject]$o
    Write-Host "$m done"
}
$rows | ConvertTo-Json -Depth 3 | Set-Content $Out
[void](Set-ComboIndex 'ModeCombobox' ([array]::IndexOf($Modes, $EndOn)))
Write-Host "ended on: $($Modes[(Get-ComboIndex 'ModeCombobox')])"
