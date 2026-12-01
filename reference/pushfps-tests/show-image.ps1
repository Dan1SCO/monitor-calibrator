# Show one image 1:1, borderless and topmost, on a display (default the loop display at X=5120), for a set time.
# Used to feed fixed GTA 6 stills through Elgato + PushFPS for look comparisons. Usage: show-image.ps1 -Path a.png -Seconds 8
param([string]$Path, [int]$X = 5120, [int]$W = 2560, [int]$H = 1440, [int]$Seconds = 8)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System.Runtime.InteropServices; public static class Dpi3 { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Dpi3]::SetProcessDPIAware()
$img = [System.Drawing.Image]::FromFile($Path)
$f = New-Object System.Windows.Forms.Form
$f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.TopMost = $true; $f.ShowInTaskbar = $false; $f.BackColor = 'Black'
$f.Bounds = New-Object System.Drawing.Rectangle $X, 0, $W, $H
$f.Add_Paint({ param($s, $e) $e.Graphics.InterpolationMode = 'NearestNeighbor'; $e.Graphics.DrawImage($img, 0, 0, $W, $H) })
$t = New-Object System.Windows.Forms.Timer; $t.Interval = $Seconds * 1000; $t.Add_Tick({ $f.Close() }); $t.Start()
[System.Windows.Forms.Application]::Run($f)
