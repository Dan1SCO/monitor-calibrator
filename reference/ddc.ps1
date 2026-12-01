# DDC/CI on one display (default DISPLAY1, the MSI MPG 271QR X50; -Display '\\.\DISPLAY2' is the ROG PG27AQN).
# -Set "10=80,87=0" writes (hex VCP code = decimal value) then reads.
# -NoCaps skips the capabilities request; -Codes "10,16,18,1A" reads only those (hex). Defaults keep the full read.
param([string]$Set, [switch]$NoCaps, [string]$Codes, [string]$Display = '\\.\DISPLAY1')
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Ddc {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct PM { public IntPtr h; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string d; }
  public delegate bool MEP(IntPtr hm, IntPtr hdc, IntPtr r, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr clip, MEP cb, IntPtr p);
  [DllImport("dxva2.dll")] public static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(IntPtr hm, out uint n);
  [DllImport("dxva2.dll")] public static extern bool GetPhysicalMonitorsFromHMONITOR(IntPtr hm, uint n, [Out] PM[] a);
  [DllImport("dxva2.dll")] public static extern bool GetCapabilitiesStringLength(IntPtr h, out uint len);
  [DllImport("dxva2.dll", CharSet=CharSet.Ansi)] public static extern bool CapabilitiesRequestAndCapabilitiesReply(IntPtr h, StringBuilder s, uint len);
  [DllImport("dxva2.dll")] public static extern bool GetVCPFeatureAndVCPFeatureReply(IntPtr h, byte code, IntPtr type, out uint cur, out uint max);
  [DllImport("dxva2.dll")] public static extern bool SetVCPFeature(IntPtr h, byte code, uint val);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct MI { public int cb; public int l,t,r,b, wl,wt,wr,wb; public int f; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dev; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool GetMonitorInfo(IntPtr hm, ref MI mi);
  public static System.Collections.Generic.List<IntPtr> Mons = new System.Collections.Generic.List<IntPtr>();
  public static System.Collections.Generic.List<string> Devs = new System.Collections.Generic.List<string>();
  public static void Enum() { Mons.Clear(); Devs.Clear(); EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (hm, a, b, c) => { var mi = new MI(); mi.cb = Marshal.SizeOf(mi); GetMonitorInfo(hm, ref mi); Mons.Add(hm); Devs.Add(mi.dev); return true; }, IntPtr.Zero); }
}
'@
[Ddc]::Enum()
for ($i = 0; $i -lt [Ddc]::Mons.Count; $i++) {
  if ([Ddc]::Devs[$i] -ne $Display) { continue }
  $n = 0; [void][Ddc]::GetNumberOfPhysicalMonitorsFromHMONITOR([Ddc]::Mons[$i], [ref]$n)
  $pm = New-Object 'Ddc+PM[]' $n; [void][Ddc]::GetPhysicalMonitorsFromHMONITOR([Ddc]::Mons[$i], $n, $pm)
  $h = $pm[0].h
  "monitor: $([Ddc]::Devs[$i]) $($pm[0].d)"
  if ($Set) {
    foreach ($kv in $Set.Split(',')) { $c, $v = $kv.Split('='); $ok = [Ddc]::SetVCPFeature($h, [Convert]::ToByte($c, 16), [uint32]$v); "set 0x$c=$v ok=$ok"; Start-Sleep -Milliseconds 300 }
  }
  if (-not $NoCaps) { $len = 0; if ([Ddc]::GetCapabilitiesStringLength($h, [ref]$len)) { $sb = New-Object Text.StringBuilder ([int]$len); [void][Ddc]::CapabilitiesRequestAndCapabilitiesReply($h, $sb, $len); "caps: " + $sb.ToString() } else { "caps: none" } }
  $list = if ($Codes) { $Codes.Split(',') | ForEach-Object { [Convert]::ToInt32($_.Trim(), 16) } } else { 0x10,0x12,0x14,0x16,0x18,0x1A,0x6C,0x6E,0x70,0x72,0x87,0x8D,0xD6,0xDC,0xDF,0xE0,0xE1,0xE2,0xE3,0xE4,0xE5,0xE6,0xE7,0xE8,0xE9,0xEA,0xEB,0xEC,0xED,0xEE,0xEF,0xF0,0xF1,0xF2,0xF3,0xF4,0xF5,0xF6,0xF7,0xF8,0xF9,0xFA,0xFB,0xFC,0xFD,0xFE }
  foreach ($c in $list) {
    $cur = 0; $max = 0
    if ([Ddc]::GetVCPFeatureAndVCPFeatureReply($h, [byte]$c, [IntPtr]::Zero, [ref]$cur, [ref]$max)) { "{0:X2}: cur={1} max={2}" -f $c, $cur, $max }
  }
}
