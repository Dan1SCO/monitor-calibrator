# One ghosting run: play the 30-fps-doubled test clip fullscreen on the loop display (DISPLAY3) with ffplay, record
# PushFPS's output (fullscreen on the MSI) with its F8 shortcut, then score the recording against the ground truth.
# PushFPS must already be fullscreen on the MSI with the preset under test. Usage: ghost-run.ps1 -M 3 -Name pure90
param([int]$M, [string]$Name, [string]$Clip = '', [int]$Seconds = 16, [switch]$NoScore)
$t = $PSScriptRoot
$work = if ($M -eq 3) { "$t\work-m3-12s" } else { "$t\work-m$M" }
if (-not $Clip) { $Clip = "$work\play5994.mp4" }
$rec = "$env:USERPROFILE\Videos\PushFPS"
$before = @(Get-ChildItem $rec -File -ErrorAction SilentlyContinue | ForEach-Object FullName)
$play = Start-Process ffplay -PassThru -WindowStyle Normal -ArgumentList @('-hide_banner', '-loglevel', 'error', '-an', '-noborder',
    '-left', '5120', '-top', '0', '-x', '2560', '-y', '1440', '-loop', '0', "`"$Clip`"")
Start-Sleep -Seconds 4
& "$t\input.ps1" -Click 3840, 300 -Wait 400 | Out-Null           # focus PushFPS (fullscreen on the MSI)
Add-Type -AssemblyName System.Windows.Forms
[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point 1280, 100
& "$t\input.ps1" -Key F8 -Wait 100 | Out-Null
Start-Sleep -Seconds $Seconds
& "$t\input.ps1" -Click 3840, 300 -Wait 300 | Out-Null
[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point 1280, 100
& "$t\input.ps1" -Key F8 -Wait 100 | Out-Null
Start-Sleep -Seconds 4
Stop-Process -Id $play.Id -ErrorAction SilentlyContinue
$new = Get-ChildItem $rec -File | Where-Object { $before -notcontains $_.FullName } | Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $new) { throw "no new recording in $rec" }
$dest = "$t\rec-$Name$($new.Extension)"; Copy-Item $new.FullName $dest
"recording: $($new.FullName) -> $dest"
& ffprobe -v error -select_streams v:0 -show_entries stream=codec_name,width,height,pix_fmt,color_range,color_space,avg_frame_rate,nb_frames -of compact $dest
if ($NoScore) { return }
& bash (($t -replace '\\', '/') + '/score-recording-m.sh') $M ($dest -replace '\\', '/') ("$work/gt.mkv" -replace '\\', '/') 2 8 ("$t/score-$Name" -replace '\\', '/') 2>&1 | Tee-Object "$t\score-$Name.txt"
