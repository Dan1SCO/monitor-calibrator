# Make one display the primary (main) display and lay the others out around it, then move every visible top-level
# window that sits on another display onto the primary, keeping its position within the screen.
# Usage: set-primary.ps1 -Primary '\\.\DISPLAY1' -Left '\\.\DISPLAY2' -Right '\\.\DISPLAY3'
param([string]$Primary = '\\.\DISPLAY1', [string]$Left = '\\.\DISPLAY2', [string]$Right = '\\.\DISPLAY3', [switch]$NoMove, [switch]$MoveOnly,
    [string]$MoveFrom = '')   # display whose windows move onto the primary (default: -Left)
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Collections.Generic; using System.Text;
public static class Prim {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  public struct DEVMODE { [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string n; public short a,b,dmSize,c; public int dmFields; public int x,y,o,fo; public short d1,d2,d3,d4,d5; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string fn; public short lp; public int bpp,w,h,fl,hz; public int r1,r2,r3,r4,r5,r6,r7,r8; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool EnumDisplaySettings(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int ChangeDisplaySettingsEx(string dev, ref DEVMODE dm, IntPtr h, int flags, IntPtr p);
  [DllImport("user32.dll")] public static extern int ChangeDisplaySettings(IntPtr dm, int flags);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L,T,R,B; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern int GetWindowTextLength(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int ht, int f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static List<IntPtr> Windows() { var l = new List<IntPtr>(); EnumWindows((h, p) => { if (IsWindowVisible(h) && GetWindowTextLength(h) > 0) l.Add(h); return true; }, IntPtr.Zero); return l; }
}
'@
[void][Prim]::SetProcessDPIAware()
function Get-Mode($d) { $m = New-Object Prim+DEVMODE; $m.dmSize = [Runtime.InteropServices.Marshal]::SizeOf($m); [void][Prim]::EnumDisplaySettings($d, -1, [ref]$m); $m }
$p = Get-Mode $Primary; $l = Get-Mode $Left; $r = Get-Mode $Right
if (-not $MoveOnly) {
$oldLeftX = $l.x; $oldLeftY = $l.y; $oldLeftW = $l.w
$CDS_UPDATEREGISTRY = 0x1; $CDS_SET_PRIMARY = 0x10; $CDS_NORESET = 0x10000000; $DM_POSITION = 0x20
$p.x = 0; $p.y = 0; $p.dmFields = $DM_POSITION
$l.x = -$l.w; $l.y = 0; $l.dmFields = $DM_POSITION
$r.x = $p.w; $r.y = 0; $r.dmFields = $DM_POSITION
"primary: " + [Prim]::ChangeDisplaySettingsEx($Primary, [ref]$p, [IntPtr]::Zero, $CDS_UPDATEREGISTRY -bor $CDS_SET_PRIMARY -bor $CDS_NORESET, [IntPtr]::Zero)
"left:    " + [Prim]::ChangeDisplaySettingsEx($Left, [ref]$l, [IntPtr]::Zero, $CDS_UPDATEREGISTRY -bor $CDS_NORESET, [IntPtr]::Zero)
"right:   " + [Prim]::ChangeDisplaySettingsEx($Right, [ref]$r, [IntPtr]::Zero, $CDS_UPDATEREGISTRY -bor $CDS_NORESET, [IntPtr]::Zero)
# Apply the queued layout with ChangeDisplaySettings(NULL, 0); the Ex form with a null device returned -5 (BADPARAM).
"apply:   " + [Prim]::ChangeDisplaySettings([IntPtr]::Zero, 0) + "  (0 = changed)"
Start-Sleep -Seconds 3
foreach ($d in $Primary, $Left, $Right) { $m = Get-Mode $d; "$d at $($m.x),$($m.y) $($m.w)x$($m.h) @ $($m.hz) Hz" }
}
if ($NoMove) { return }
# Move windows now on the left display (x < 0) onto the primary.
$nl = Get-Mode $(if ($MoveFrom) { $MoveFrom } else { $Left }); $pm = Get-Mode $Primary
foreach ($h in [Prim]::Windows()) {
  $rc = New-Object Prim+RECT; [void][Prim]::GetWindowRect($h, [ref]$rc)
  $cx = ($rc.L + $rc.R) / 2; $cy = ($rc.T + $rc.B) / 2
  if ($cx -ge $nl.x -and $cx -lt ($nl.x + $nl.w) -and -not [Prim]::IsIconic($h)) {
    $sb = New-Object Text.StringBuilder 200; [void][Prim]::GetWindowText($h, $sb, 200)
    $max = [Prim]::IsZoomed($h); if ($max) { [void][Prim]::ShowWindow($h, 9) }   # restore before moving
    [void][Prim]::GetWindowRect($h, [ref]$rc)
    $nx = $rc.L - $nl.x + $pm.x; [void][Prim]::SetWindowPos($h, [IntPtr]::Zero, $nx, $rc.T, 0, 0, 0x0001 -bor 0x0004 -bor 0x0010)   # NOSIZE|NOZORDER|NOACTIVATE
    if ($max) { [void][Prim]::ShowWindow($h, 3) }
    "moved: $($sb.ToString())"
  }
}
