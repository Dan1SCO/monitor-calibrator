# Import a Gaming Intelligence profile file (all 11 modes) through GI's own Import button. Needs an elevated session.
# Usage: import-profile.ps1 -File <path to exported/edited profile .txt>
param([string]$File)
. "$PSScriptRoot\gi.ps1"
if (-not (Test-Path $File)) { throw "no file $File" }
$dlg = [W]::List((Get-Process GamingIntelligence).Id) | Where-Object { $_ -match '\|True\|Open\|#32770' } | Select-Object -First 1
if (-not $dlg) {
    # Bring GI forward first and let it settle: it can move when activated, so read the button's place afterwards.
    [void][W]::SetForegroundWindow((Get-WinHandle)); Start-Sleep 1
    $b = Find-Id 'ImportProfileBtn'; $r = $b.Current.BoundingRectangle
    [W]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
}
for ($w = 0; $w -lt 20 -and -not $dlg; $w++) {
    Start-Sleep -Milliseconds 500
    $dlg = [W]::List((Get-Process GamingIntelligence).Id) | Where-Object { $_ -match '\|True\|Open\|#32770' } | Select-Object -First 1
}
if (-not $dlg) { throw 'Open dialog did not appear' }
& "$PSScriptRoot\file-dialog.ps1" -Hwnd ([long]$dlg.Split('|')[0]) -Path $File
Start-Sleep 3
$names = 'All Profiles', 'Eco', 'User', 'Premium Color', 'FPS', 'Racing', 'RTS', 'RPG', 'Black-White', 'sRGB', 'Adobe RGB', 'Display P3'
function Get-Cbs { Get-AllEls | Where-Object { $_.Current.ControlType -eq $CT::CheckBox -and $_.Current.Name -in $names } }
for ($i = 0; $i -lt 3; $i++) {
    $c = @(Get-Cbs); if ($c.Count -eq 12 -and -not ($c | Where-Object { (Get-ElValue $_) -ne 'toggle=On' })) { break }
    $all = $c | Where-Object { $_.Current.Name -eq 'All Profiles' } | Select-Object -First 1; $r = $all.Current.BoundingRectangle
    [W]::Click([int]($r.X + 10), [int]($r.Y + $r.Height / 2)); Start-Sleep -Milliseconds 800
}
$on = @(Get-Cbs | Where-Object { (Get-ElValue $_) -eq 'toggle=On' }).Count
if ($on -ne 12) { throw "only $on of 12 profile boxes ticked; not importing" }
$imp = Get-AllEls | Where-Object { $_.Current.ControlType -eq $CT::Button -and $_.Current.Name -eq 'Import' } | Select-Object -First 1
$r = $imp.Current.BoundingRectangle; [W]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
Start-Sleep 15
"imported $File; mode now: " + $Modes[(Get-ComboIndex 'ModeCombobox')]
