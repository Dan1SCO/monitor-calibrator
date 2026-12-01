# Click-to-flash window for the Reflex Latency Analyzer test: borderless, topmost, black; each left mouse press turns it
# fully white for 100 ms. The analyzer times the physical click (USB, mouse on the PG27AQN's red port) to the light
# change on the PG27AQN. Place it on the loop display (X=5120) to send the flash through Elgato + PushFPS, or on the
# PG27AQN itself (X=0) for the direct baseline. Esc closes it. Usage: flash.ps1 -X 5120
param([int]$X = 5120, [int]$W = 2560, [int]$H = 1440)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System.Runtime.InteropServices; public static class Dpi2 { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Dpi2]::SetProcessDPIAware()
$f = New-Object System.Windows.Forms.Form
$f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.TopMost = $true; $f.BackColor = 'Black'; $f.Cursor = [System.Windows.Forms.Cursors]::Cross
$f.Bounds = New-Object System.Drawing.Rectangle $X, 0, $W, $H
$off = New-Object System.Windows.Forms.Timer; $off.Interval = 100; $off.Add_Tick({ $f.BackColor = 'Black'; $off.Stop() })
$f.Add_MouseDown({ $f.BackColor = 'White'; $f.Refresh(); $off.Stop(); $off.Start() })
$f.Add_KeyDown({ param($s, $e) if ($e.KeyCode -eq 'Escape') { $f.Close() } })
[System.Windows.Forms.Application]::Run($f)
