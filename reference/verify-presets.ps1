# Read-only: switch to each picture mode in Gaming Intelligence, confirm the switch took, then compare the monitor (DDC/CI)
# and GI's controls with preset-plan.json. Changes nothing but the active mode; ends on the plan's endOn mode.
param([string]$PlanFile = "$PSScriptRoot\preset-plan.json", [string]$Out = "$PSScriptRoot\presets-verified.json")
. "$PSScriptRoot\gi.ps1"
$plan = Get-Content $PlanFile -Raw | ConvertFrom-Json
function Read-Ddc { $h = @{}; foreach ($l in (pwsh -NoProfile -File $DdcScript)) { if ($l -match '^([0-9A-F]{2}): cur=(\d+)') { $h[$Matches[1]] = [int]$Matches[2] } }; $h }
function Switch-Mode([int]$idx) {
    for ($t = 0; $t -lt 3; $t++) {
        [void](Set-ComboIndex 'ModeCombobox' $idx); Start-Sleep -Seconds (3 + $t * 2)
        $now = Get-ComboIndex 'ModeCombobox'
        if ($now -eq $idx) { return $true }
    }
    $false
}
[void][W]::SetForegroundWindow((Get-WinHandle))
$rows = New-Object System.Collections.Generic.List[object]
foreach ($m in $plan.modes) {
    $idx = [array]::IndexOf($Modes, $m.mode)
    if (-not (Switch-Mode $idx)) { $rows.Add([pscustomobject]@{ Mode = $m.mode; Switched = $false }); Write-Host "$($m.mode): could not switch"; continue }
    $d = Read-Ddc
    $ct = $ColourTemps[(Get-ComboIndex 'ColorTemperatureCombobox')]
    $g = (Get-Val 'GammaCombobox') -replace '^sel=', ''
    $ie = (Get-Val 'ImageEnhancementCombobox') -replace '^sel=', ''
    $lbl = (Get-Val 'LowBlueCbx') -replace '^toggle=', ''
    $checks = [ordered]@{
        Brightness = ($d['10'] -eq $m.brightness)
        Sharpness  = ($d['87'] -eq $m.sharpness)
        ColourTemp = (-not $m.colourTemp -or $ct -like "$($m.colourTemp)*")
        Gamma      = ($g -like "$($m.gamma)*")
        ImageEnh   = ($ie -like "$($m.imageEnhancement)*")
    }
    $row = [pscustomobject]@{
        Mode = $m.mode; Switched = $true
        Monitor = "bri=$($d['10']) con=$($d['12']) shp=$($d['87']) preset=$($d['14']) rgb=$($d['16'])/$($d['18'])/$($d['1A'])"
        GI = "CT=$ct gamma=$g IE=$ie LBL=$lbl"
        AllOK = -not ($checks.Values -contains $false)
        Failed = (($checks.GetEnumerator() | Where-Object { -not $_.Value } | ForEach-Object Key) -join ',')
    }
    $rows.Add($row)
    Write-Host "$($m.mode): $($row.Monitor) | $($row.GI) | OK=$($row.AllOK) $($row.Failed)"
    $rows | ConvertTo-Json -Depth 4 | Set-Content $Out
}
[void](Switch-Mode ([array]::IndexOf($Modes, $plan.endOn)))
Write-Host "ended on: $($Modes[(Get-ComboIndex 'ModeCombobox')])"
