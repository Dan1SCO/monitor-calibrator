# For each GTA 6 still: show it on the loop display, let PushFPS settle, focus PushFPS (windowed on the MSI) and press
# F7 (PushFPS screenshot of the processed picture), then copy the new screenshot to footage-yt\looks\<Label>-<still>.png.
# Usage: look-shots.ps1 -Label light40
param([string]$Label, [int]$Settle = 4)
$t = $PSScriptRoot; $s = "$t\footage-yt\stills"; $out = "$t\footage-yt\looks"; New-Item -ItemType Directory -Force $out | Out-Null
$dirs = @("$env:USERPROFILE\Pictures\PushFPS", "$env:USERPROFILE\Videos\PushFPS", "$env:USERPROFILE\Pictures\Screenshots")
function Get-Shots { foreach ($d in $dirs) { Get-ChildItem $d -File -Include *.png, *.jpg, *.jxr -Recurse -ErrorAction SilentlyContinue } }
foreach ($img in Get-ChildItem $s -Filter 'still-*.png' | Sort-Object Name) {
    $before = @(Get-Shots | ForEach-Object FullName)
    $p = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile', '-File', "$t\show-image.ps1", '-Path', $img.FullName, '-Seconds', ($Settle + 6))
    Start-Sleep -Seconds $Settle
    & "$t\input.ps1" -Click 3712, 223 -Wait 400 | Out-Null
    & "$t\input.ps1" -Key F7 -Wait 2500 | Out-Null
    $new = Get-Shots | Where-Object { $before -notcontains $_.FullName } | Sort-Object LastWriteTime | Select-Object -Last 1
    if ($new) { Copy-Item $new.FullName "$out\$Label-$($img.BaseName)$($new.Extension)"; "$($img.BaseName): $($new.FullName)" } else { "$($img.BaseName): no screenshot found" }
    Wait-Process -Id $p.Id -Timeout 15 -ErrorAction SilentlyContinue
}
