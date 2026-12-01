# Show a 16-step grey wedge (codes 0,17,...,255, left to right, full height) borderless and topmost on one display,
# for reading capture-path code values. Usage: wedge.ps1 -X 5120 -Seconds 60   (X = left edge of the display)
param([int]$X = 5120, [int]$W = 2560, [int]$H = 1440, [int]$Seconds = 60)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System.Runtime.InteropServices; public static class Dpi { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Dpi]::SetProcessDPIAware()
$f = New-Object System.Windows.Forms.Form
$f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.TopMost = $true; $f.ShowInTaskbar = $false
$f.Bounds = New-Object System.Drawing.Rectangle $X, 0, $W, $H
$f.Add_Paint({ param($s, $e)
    for ($k = 0; $k -lt 16; $k++) { $c = [int]($k * 17); $b = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb($c, $c, $c))
        $e.Graphics.FillRectangle($b, [int]($k * $W / 16), 0, [int]($W / 16) + 1, $H) } })
$t = New-Object System.Windows.Forms.Timer; $t.Interval = $Seconds * 1000; $t.Add_Tick({ $f.Close() }); $t.Start()
[System.Windows.Forms.Application]::Run($f)
