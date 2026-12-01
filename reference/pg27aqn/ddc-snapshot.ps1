# READ-ONLY DDC/CI snapshot of DISPLAY2 (ROG PG27AQN). Only Get VCP calls; SetVCPFeature is not declared.
# Usage: ddc-snapshot.ps1 -Label "racing-after-osd-switch"   (appends one JSON line to snapshots.jsonl beside this script)
# Use it before and after an OSD mode change to learn whether gains, brightness and gamma are stored per GameVisual mode.
param([string]$Label = '', [string]$Dev = '\\.\DISPLAY2')
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class DdcS {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct PM { public IntPtr h; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string d; }
  public delegate bool MEP(IntPtr hm, IntPtr hdc, IntPtr r, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MEP cb, IntPtr p);
  [DllImport("dxva2.dll")] public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr hm, out uint n);
  [DllImport("dxva2.dll")] public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr hm, uint n, [Out] PM[] a);
  [DllImport("dxva2.dll")] public static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr h, byte code, IntPtr type, out uint cur, out uint max);
  [DllImport("dxva2.dll")] public static extern bool DestroyPhysicalMonitors(uint n, [In] PM[] a);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct MI { public int cb; public int l,t,r,b, wl,wt,wr,wb; public int f; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dev; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool GetMonitorInfo(IntPtr hm, ref MI mi);
  public static System.Collections.Generic.List<IntPtr> Mons = new System.Collections.Generic.List<IntPtr>();
  public static System.Collections.Generic.List<string> Devs = new System.Collections.Generic.List<string>();
  public static void Enum() { EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (hm, a, b, c) => { var mi = new MI(); mi.cb = Marshal.SizeOf(mi); GetMonitorInfo(hm, ref mi); Mons.Add(hm); Devs.Add(mi.dev); return true; }, IntPtr.Zero); }
}
'@
[DdcS]::Enum()
$codes = 0x10, 0x12, 0x14, 0x16, 0x18, 0x1A, 0x2E, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x72, 0x8A, 0xCA, 0xDC, 0xE0, 0xE1, 0xE2, 0xE3, 0xE6, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF
for ($i = 0; $i -lt [DdcS]::Mons.Count; $i++) {
  if ([DdcS]::Devs[$i] -ne $Dev) { continue }
  $n = 0; [void][DdcS]::GetNumberOfPhysicalMonitorsFromHMONITOR([DdcS]::Mons[$i], [ref]$n)
  $pm = New-Object 'DdcS+PM[]' $n; [void][DdcS]::GetPhysicalMonitorsFromHMONITOR([DdcS]::Mons[$i], $n, $pm)
  $h = $pm[0].h; $o = [ordered]@{ time = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'); label = $Label; dev = $Dev }
  foreach ($c in $codes) {
    $cur = 0; $max = 0
    if ([DdcS]::GetVCPFeatureAndVCPFeatureReply($h, [byte]$c, [IntPtr]::Zero, [ref]$cur, [ref]$max)) { $o['{0:X2}' -f $c] = "$cur/$max" }
  }
  [void][DdcS]::DestroyPhysicalMonitors($n, $pm)
  $line = $o | ConvertTo-Json -Compress
  Add-Content -LiteralPath "$PSScriptRoot\snapshots.jsonl" -Value $line
  $line
}
