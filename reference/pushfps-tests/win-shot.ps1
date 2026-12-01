# Screenshot a top-level window by process name (screen copy of its rectangle, so GPU-drawn Qt windows show).
# Usage: win-shot.ps1 -Process PushFPS -Out shot.png   Prints the window rectangle (screen coordinates).
param([string]$Process = 'PushFPS', [string]$Out = "$PSScriptRoot\shot.png")
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class WS {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[void][WS]::SetProcessDPIAware()
$h = (Get-Process $Process | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1).MainWindowHandle
$r = New-Object WS+RECT; [void][WS]::GetWindowRect($h, [ref]$r)
$w = $r.R - $r.L; $ht = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $ht
$g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size); $bmp.Save($Out)
"window $($r.L),$($r.T) - $($r.R),$($r.B)  ($w x $ht) -> $Out"
