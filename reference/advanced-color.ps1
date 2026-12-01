# Read (and optionally set) each display's Windows HDR / Advanced Color state via DisplayConfig
# (DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO = 9, SET_ADVANCED_COLOR_STATE = 10).
# Usage: advanced-color.ps1            (read all)    advanced-color.ps1 -Device '\\.\DISPLAY2' -Hdr Off
param([string]$Device, [ValidateSet('', 'On', 'Off')][string]$Hdr = '')
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class AC {
  [StructLayout(LayoutKind.Sequential)] public struct LUID { public uint Low; public int High; }
  [StructLayout(LayoutKind.Sequential)] public struct PATH_SOURCE { public LUID adapterId; public uint id; public uint modeInfoIdx; public uint statusFlags; }
  [StructLayout(LayoutKind.Sequential)] public struct RATIONAL { public uint n, d; }
  [StructLayout(LayoutKind.Sequential)] public struct PATH_TARGET { public LUID adapterId; public uint id; public uint modeInfoIdx; public uint outputTechnology; public uint rotation; public uint scaling; public RATIONAL refreshRate; public uint scanLineOrdering; public bool targetAvailable; public uint statusFlags; }
  [StructLayout(LayoutKind.Sequential)] public struct PATH { public PATH_SOURCE src; public PATH_TARGET tgt; public uint flags; }
  [StructLayout(LayoutKind.Sequential, Size=64)] public struct MODE { public uint infoType; public uint id; public LUID adapterId; }
  [StructLayout(LayoutKind.Sequential)] public struct HDR { public uint type; public uint size; public LUID adapterId; public uint id; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct SRCNAME { public HDR h; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string name; }
  [StructLayout(LayoutKind.Sequential)] public struct ACINFO { public HDR h; public uint value; public uint colorEncoding; public uint bitsPerColorChannel; }
  [StructLayout(LayoutKind.Sequential)] public struct ACSET { public HDR h; public uint value; }
  [DllImport("user32.dll")] public static extern int GetDisplayConfigBufferSizes(uint f, out uint np, out uint nm);
  [DllImport("user32.dll")] public static extern int QueryDisplayConfig(uint f, ref uint np, [Out] PATH[] p, ref uint nm, [Out] MODE[] m, IntPtr t);
  [DllImport("user32.dll")] public static extern int DisplayConfigGetDeviceInfo(ref SRCNAME r);
  [DllImport("user32.dll")] public static extern int DisplayConfigGetDeviceInfo(ref ACINFO r);
  [DllImport("user32.dll")] public static extern int DisplayConfigSetDeviceInfo(ref ACSET r);
}
'@
$np = 0; $nm = 0; [void][AC]::GetDisplayConfigBufferSizes(2, [ref]$np, [ref]$nm)
$p = New-Object 'AC+PATH[]' $np; $mo = New-Object 'AC+MODE[]' $nm; "query rc " + [AC]::QueryDisplayConfig(2, [ref]$np, $p, [ref]$nm, $mo, [IntPtr]::Zero)
foreach ($x in $p[0..($np - 1)]) {
  $s = New-Object AC+SRCNAME; $hd = New-Object AC+HDR; $hd.type = 1; $hd.size = [Runtime.InteropServices.Marshal]::SizeOf([type][AC+SRCNAME]); $hd.adapterId = $x.src.adapterId; $hd.id = $x.src.id; $s.h = $hd; $rs = [AC]::DisplayConfigGetDeviceInfo([ref]$s)
  $a = New-Object AC+ACINFO; $hd = New-Object AC+HDR; $hd.type = 9; $hd.size = [Runtime.InteropServices.Marshal]::SizeOf([type][AC+ACINFO]); $hd.adapterId = $x.tgt.adapterId; $hd.id = $x.tgt.id; $a.h = $hd; $ra = [AC]::DisplayConfigGetDeviceInfo([ref]$a); "  rc name $rs, colour $ra, paths $np"
  $supported = ($a.value -band 1) -ne 0; $enabled = ($a.value -band 2) -ne 0; $forced = ($a.value -band 4) -ne 0; $wcg = ($a.value -band 8) -ne 0
  "{0}: HDR/advanced colour supported={1} enabled={2} wideColourEnforced={3} forceDisabled={4} bpc={5}" -f $s.name, $supported, $enabled, $forced, $wcg, $a.bitsPerColorChannel
  if ($Hdr -and $s.name -eq $Device) {
    $set = New-Object AC+ACSET; $hd = New-Object AC+HDR; $hd.type = 10; $hd.size = [Runtime.InteropServices.Marshal]::SizeOf([type][AC+ACSET]); $hd.adapterId = $x.tgt.adapterId; $hd.id = $x.tgt.id; $set.h = $hd; $set.value = [uint32]($Hdr -eq 'On')
    "  set HDR $Hdr -> " + [AC]::DisplayConfigSetDeviceInfo([ref]$set) + " (0 = done)"
  }
}


