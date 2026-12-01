# READ-ONLY DDC/CI on DISPLAY2 (ASUS ROG PG27AQN). Uses only capabilities request and Get VCP; never SetVCPFeature.
param([string]$Dev = '\\.\DISPLAY2')
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class DdcR {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct PM { public IntPtr h; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string d; }
  public delegate bool MEP(IntPtr hm, IntPtr hdc, IntPtr r, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MEP cb, IntPtr p);
  [DllImport("dxva2.dll")] public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr hm, out uint n);
  [DllImport("dxva2.dll")] public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr hm, uint n, [Out] PM[] a);
  [DllImport("dxva2.dll")] public static extern bool GetCapabilitiesStringLength(IntPtr h, out uint len);
  [DllImport("dxva2.dll", CharSet=CharSet.Ansi)] public static extern bool CapabilitiesRequestAndCapabilitiesReply(IntPtr h, StringBuilder s, uint len);
  [DllImport("dxva2.dll")] public static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr h, byte code, IntPtr type, out uint cur, out uint max);
  [DllImport("dxva2.dll")] public static extern bool DestroyPhysicalMonitors(uint n, [In] PM[] a);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct MI { public int cb; public int l,t,r,b, wl,wt,wr,wb; public int f; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dev; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool GetMonitorInfo(IntPtr hm, ref MI mi);
  public static System.Collections.Generic.List<IntPtr> Mons = new System.Collections.Generic.List<IntPtr>();
  public static System.Collections.Generic.List<string> Devs = new System.Collections.Generic.List<string>();
  public static void Enum() { EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (hm, a, b, c) => { var mi = new MI(); mi.cb = Marshal.SizeOf(mi); GetMonitorInfo(hm, ref mi); Mons.Add(hm); Devs.Add(mi.dev); return true; }, IntPtr.Zero); }
}
'@
[DdcR]::Enum()
for ($i = 0; $i -lt [DdcR]::Mons.Count; $i++) {
  if ([DdcR]::Devs[$i] -ne $Dev) { continue }
  $n = 0; [void][DdcR]::GetNumberOfPhysicalMonitorsFromHMONITOR([DdcR]::Mons[$i], [ref]$n)
  $pm = New-Object 'DdcR+PM[]' $n; [void][DdcR]::GetPhysicalMonitorsFromHMONITOR([DdcR]::Mons[$i], $n, $pm)
  $h = $pm[0].h
  "monitor: $([DdcR]::Devs[$i]) $($pm[0].d)"
  $len = 0
  if ([DdcR]::GetCapabilitiesStringLength($h, [ref]$len)) { $sb = New-Object Text.StringBuilder ([int]$len + 1); [void][DdcR]::CapabilitiesRequestAndCapabilitiesReply($h, $sb, $len); "caps: " + $sb.ToString() } else { "caps: none" }
  # standard MCCS read codes plus a probe of every code 0x00-0xFF (reads only)
  foreach ($c in 0..255) {
    $cur = 0; $max = 0
    if ([DdcR]::GetVCPFeatureAndVCPFeatureReply($h, [byte]$c, [IntPtr]::Zero, [ref]$cur, [ref]$max)) { "{0:X2}: cur={1} max={2}" -f $c, $cur, $max }
  }
  [void][DdcR]::DestroyPhysicalMonitors($n, $pm)
}
