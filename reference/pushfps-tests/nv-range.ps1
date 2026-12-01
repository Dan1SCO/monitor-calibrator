# Read or set a display's NVIDIA output colour format and dynamic range (the NVIDIA Control Panel "Output dynamic
# range" setting) through NvAPI_Disp_ColorControl. Range: Full (VESA 0-255), Limited (CEA 16-235), Auto.
# Usage: nv-range.ps1 -Display '\\.\DISPLAY3'            (read)
#        nv-range.ps1 -Display '\\.\DISPLAY3' -Range Limited
param([string]$Display = '\\.\DISPLAY3', [ValidateSet('', 'Full', 'Limited', 'Auto')][string]$Range = '')
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Nv {
  [DllImport("nvapi64.dll", EntryPoint = "nvapi_QueryInterface", CallingConvention = CallingConvention.Cdecl)]
  static extern IntPtr QI(uint id);
  [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int InitFn();
  [UnmanagedFunctionPointer(CallingConvention.Cdecl, CharSet = CharSet.Ansi)] delegate int IdByNameFn(string name, out uint id);
  [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int ColorFn(uint id, byte[] data);
  static T F<T>(uint id) { return Marshal.GetDelegateForFunctionPointer<T>(QI(id)); }
  public static int Init() { return F<InitFn>(0x0150E828)(); }
  public static int IdByName(string n, out uint id) { return F<IdByNameFn>(0xAE457190)(n, out id); }
  // NV_COLOR_DATA_V5: version u32 @0, size u16 @4, cmd u8 @6, colorFormat u8 @8, colorimetry u8 @9, dynamicRange u8 @10,
  // bpc enum @12, colorSelectionPolicy enum @16, depth enum @20; sizeof 24, version = 24 | 5<<16.
  public static int Color(uint id, byte[] d) { return F<ColorFn>(0x92F9D80D)(id, d); }
}
'@
function New-ColorData([byte]$cmd) { $b = New-Object byte[] 24; [BitConverter]::GetBytes([uint32](24 -bor (5 -shl 16))).CopyTo($b, 0); [BitConverter]::GetBytes([uint16]24).CopyTo($b, 4); $b[6] = $cmd; $b }
function Show([byte[]]$b, [string]$what) {
    $fmt = @{0 = 'RGB'; 1 = 'YCbCr422'; 2 = 'YCbCr444'; 3 = 'YCbCr420'; 0xFE = 'default'; 0xFF = 'auto' }[[int]$b[8]]
    $rng = @{0 = 'Full (VESA)'; 1 = 'Limited (CEA)'; 2 = 'Auto' }[[int]$b[10]]
    $pol = @{0 = 'user'; 1 = 'best quality' }[[int][BitConverter]::ToUInt32($b, 16)]
    "${what}: format $fmt, range $rng, bpc code $([BitConverter]::ToUInt32($b, 12)), policy $pol"
}
if ([Nv]::Init() -ne 0) { throw 'NvAPI_Initialize failed' }
$id = [uint32]0; $r = [Nv]::IdByName($Display, [ref]$id); if ($r -ne 0) { throw "no NVIDIA display id for $Display ($r)" }
$cur = New-ColorData 1; $r = [Nv]::Color($id, $cur); if ($r -ne 0) { throw "ColorControl GET failed ($r)" }
Show $cur "$Display now"
if ($Range) {
    $set = New-ColorData 2; [Array]::Copy($cur, 8, $set, 8, 16)
    $set[10] = @{ Full = 0; Limited = 1; Auto = 2 }[$Range]
    [BitConverter]::GetBytes([uint32]0).CopyTo($set, 16)   # policy: user
    $r = [Nv]::Color($id, $set); if ($r -ne 0) { throw "ColorControl SET failed ($r)" }
    Start-Sleep -Seconds 2
    $after = New-ColorData 1; [void][Nv]::Color($id, $after); Show $after "$Display after"
}
