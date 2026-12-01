# Apply preset-plan.json to every picture mode through Gaming Intelligence, verifying Brightness / Sharpness / colour preset
# against the monitor over DDC/CI. Writes a before/after log as JSON. Gaming Intelligence must be open on Monitor Control.
param([string]$PlanFile = "$PSScriptRoot\preset-plan.json", [string]$Out = "$PSScriptRoot\presets-applied.json", [string[]]$Only)
. "$PSScriptRoot\gi.ps1"
$plan = Get-Content $PlanFile -Raw | ConvertFrom-Json
$ddcScript = $DdcScript

function Read-Ddc {
    $h = @{}
    foreach ($l in (pwsh -NoProfile -File $ddcScript)) { if ($l -match '^([0-9A-F]{2}): cur=(\d+)') { $h[$Matches[1]] = [int]$Matches[2] } }
    $h
}
function Set-Ddc([string]$pairs) { [void](pwsh -NoProfile -File $ddcScript -Set $pairs) }

function Read-ModeState {
    $s = @{}
    foreach ($x in (Get-SliderState)) { $s[$x.Name] = "$($x.Value)$(if (-not $x.Enabled) { ' (greyed)' })" }
    $ctEl = Find-Id 'ColorTemperatureCombobox'
    $s['Colour Temperature'] = "$($ColourTemps[(Get-ComboIndex 'ColorTemperatureCombobox')])$(if (-not $ctEl.Current.IsEnabled) { ' (greyed)' })"
    $s['Gamma'] = (Get-Val 'GammaCombobox') -replace '^sel=', ''
    $s['Image Enhancement'] = (Get-Val 'ImageEnhancementCombobox') -replace '^sel=', ''
    $s['Low Blue Light'] = (Get-Val 'LowBlueCbx') -replace '^toggle=', ''
    $d = Read-Ddc
    $s['DDC'] = "bri=$($d['10']) con=$($d['12']) shp=$($d['87']) preset=$($d['14']) rgb=$($d['16'])/$($d['18'])/$($d['1A'])"
    $s
}

[void][W]::SetForegroundWindow((Get-WinHandle))
$results = New-Object System.Collections.Generic.List[object]
foreach ($m in $plan.modes) {
    if ($Only -and $m.mode -notin $Only) { continue }
    $idx = [array]::IndexOf($Modes, $m.mode)
    [void](Set-ComboIndex 'ModeCombobox' $idx); Start-Sleep -Seconds 3
    $now = $Modes[(Get-ComboIndex 'ModeCombobox')]
    if ($now -ne $m.mode) { [void](Set-ComboIndex 'ModeCombobox' $idx); Start-Sleep -Seconds 3; $now = $Modes[(Get-ComboIndex 'ModeCombobox')] }
    $before = Read-ModeState
    $notes = New-Object System.Collections.Generic.List[string]

    $notes.Add("Brightness: " + (Set-Slider 'Brightness' $m.brightness))
    $notes.Add("Sharpness: " + (Set-Slider 'Sharpness' $m.sharpness))
    if ($m.colourTemp) { $notes.Add("Colour Temperature: " + (Set-ComboIndex 'ColorTemperatureCombobox' ([array]::IndexOf($ColourTemps, $m.colourTemp)))) }
    $notes.Add("Gamma: " + (Set-Combo 'GammaCombobox' $m.gamma))
    $notes.Add("Image Enhancement: " + (Set-Combo 'ImageEnhancementCombobox' $m.imageEnhancement))
    if ($null -ne $m.lowBlueLight) { $notes.Add("Low Blue Light: " + (Set-Toggle 'LowBlueCbx' ([bool]$m.lowBlueLight))) }
    Start-Sleep -Seconds 1

    # Monitor-side check over DDC; fix over DDC once if GI's change did not land.
    $d = Read-Ddc
    if ($d['10'] -ne $m.brightness -or $d['87'] -ne $m.sharpness) {
        $notes.Add("DDC showed bri=$($d['10']) shp=$($d['87']); set over DDC")
        Set-Ddc ("10={0},87={1}" -f $m.brightness, $m.sharpness)
    }
    $after = Read-ModeState
    $results.Add([pscustomobject]@{ Mode = $m.mode; ModeReadBack = $now; Before = $before; After = $after; Notes = $notes; Why = $m.why })
    Write-Host "$($m.mode): $($after['DDC']) | CT=$($after['Colour Temperature']) G=$($after['Gamma']) IE=$($after['Image Enhancement']) LBL=$($after['Low Blue Light'])"
    $results | ConvertTo-Json -Depth 5 | Set-Content $Out
}
if (-not $Only) {
    [void](Set-ComboIndex 'ModeCombobox' ([array]::IndexOf($Modes, $plan.endOn))); Start-Sleep -Seconds 3
    Write-Host "ended on: $($Modes[(Get-ComboIndex 'ModeCombobox')])"
}
