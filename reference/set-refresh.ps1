# Set a display's refresh rate at its current resolution, then read it back. Usage: set-refresh.ps1 -Device \\.\DISPLAY1 -Hz 500
# The MSI X50 runs 500 Hz at 2560x1440 (its maximum); the ROG PG27AQN (DISPLAY2) 360 Hz.
param([string]$Device = '\\.\DISPLAY1', [int]$Hz = 500)
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Disp {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmDeviceName;
    public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra; public int dmFields;
    public int dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
    public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmFormName;
    public short dmLogPixels; public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency;
    public int dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight;
  }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool EnumDisplaySettings(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int ChangeDisplaySettingsEx(string dev, ref DEVMODE dm, IntPtr hwnd, int flags, IntPtr p);
}
'@
$dm = New-Object Disp+DEVMODE; $dm.dmSize = [Runtime.InteropServices.Marshal]::SizeOf($dm)
[void][Disp]::EnumDisplaySettings($Device, -1, [ref]$dm)
"before: $($dm.dmPelsWidth)x$($dm.dmPelsHeight) @ $($dm.dmDisplayFrequency) Hz"
$dm.dmDisplayFrequency = $Hz; $dm.dmFields = 0x400000   # DM_DISPLAYFREQUENCY
$r = [Disp]::ChangeDisplaySettingsEx($Device, [ref]$dm, [IntPtr]::Zero, 0x1, [IntPtr]::Zero)   # CDS_UPDATEREGISTRY
"ChangeDisplaySettingsEx result: $r (0 = changed)"
$dm2 = New-Object Disp+DEVMODE; $dm2.dmSize = $dm.dmSize
[void][Disp]::EnumDisplaySettings($Device, -1, [ref]$dm2)
"after: $($dm2.dmPelsWidth)x$($dm2.dmPelsHeight) @ $($dm2.dmDisplayFrequency) Hz"
