# Drive an app without UI Automation: click at screen coordinates, press keys, focus PushFPS, screenshot a screen.
# Usage: input.ps1 -Click 1200,800 | -Key F11 | -Focus | -Shot <out.png> [-Screen 0|1|2 (x offset 0/2560/5120)]
# Coordinates are physical pixels on the virtual desktop (DISPLAY2 0-2559, DISPLAY1 2560-5119, DISPLAY3 5120-7679).
param([int[]]$Click, [string]$Key, [switch]$Focus, [string]$Shot, [int]$Screen = 0, [int]$Wait = 700,
    [int[]]$ScrollAt, [int]$Notches = -3,   # -ScrollAt x,y -Notches -3 scrolls down three wheel notches there
    [string]$Text)                          # -Text 'Photoreal 90' types literal text into the focused field
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class In {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
[void][In]::SetProcessDPIAware()
if ($Focus) { $h = (Get-Process PushFPS | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1).MainWindowHandle; [void][In]::SetForegroundWindow($h) }
if ($Click) { [void][In]::SetCursorPos($Click[0], $Click[1]); Start-Sleep -Milliseconds 120; [In]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60; [In]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero) }
if ($Text) { [System.Windows.Forms.SendKeys]::SendWait(($Text -replace '([+^%~(){}\[\]])', '{$1}')) }
if ($ScrollAt) { [void][In]::SetCursorPos($ScrollAt[0], $ScrollAt[1]); Start-Sleep -Milliseconds 120; [In]::mouse_event(0x800, 0, 0, 120 * $Notches, [IntPtr]::Zero) }
if ($Key) { [System.Windows.Forms.SendKeys]::SendWait($(if ($Key.Length -gt 1 -and $Key -notmatch '^[%^+]') { "{$Key}" } else { $Key })) }   # '%z' = Alt+Z, '^l' = Ctrl+L
Start-Sleep -Milliseconds $Wait
if ($Shot) {
  $bmp = New-Object System.Drawing.Bitmap 2560, 1440; $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($Screen * 2560, 0, 0, 0, $bmp.Size); $bmp.Save($Shot); "shot -> $Shot"
}
