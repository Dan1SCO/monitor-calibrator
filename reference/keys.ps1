# Send keys and move windows. Dot-source. Send-Key 'F11' sends to the foreground window.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Keys {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hgt, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  public struct RECT { public int l, t, r, b; }
  public static void Tap(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(50); keybd_event(vk, 0, 2, UIntPtr.Zero); }
}
'@
$VK = @{ F11 = 0x7A; Esc = 0x1B; Enter = 0x0D; Tab = 0x09 }
function Send-Key([string]$name) { [Keys]::Tap([byte]$VK[$name]) }
function Get-Rect([IntPtr]$h) { $r = New-Object Keys+RECT; [void][Keys]::GetWindowRect($h, [ref]$r); "$($r.l),$($r.t),$($r.r),$($r.b)" }
