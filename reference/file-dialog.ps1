# Fill a Windows Open/Save file dialog and press its OK button with Win32 messages. Usage: file-dialog.ps1 -Hwnd <dialog hwnd> -Path <file>
param([long]$Hwnd, [string]$Path)
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Dlg {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr dlg, int id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
}
'@
$dlg = [IntPtr]$Hwnd
# File name box: ComboBoxEx32 > ComboBox > Edit (control id 1148 / 1001 depending on dialog), fall back to a search.
$cbx = [Dlg]::FindWindowEx($dlg, [IntPtr]::Zero, 'DUIViewWndClassName', $null)
$edit = [IntPtr]::Zero
foreach ($id in 1148, 1001) {
  $h = [Dlg]::GetDlgItem($dlg, $id)
  if ($h -ne [IntPtr]::Zero) { $e = [Dlg]::FindWindowEx($h, [IntPtr]::Zero, 'ComboBox', $null); if ($e -ne [IntPtr]::Zero) { $e = [Dlg]::FindWindowEx($e, [IntPtr]::Zero, 'Edit', $null) } else { $e = [Dlg]::FindWindowEx($h, [IntPtr]::Zero, 'Edit', $null) }; if ($e -eq [IntPtr]::Zero) { $e = $h }; $edit = $e; break }
}
if ($edit -eq [IntPtr]::Zero) {
  # Walk: DUIViewWndClassName > DirectUIHWND > FloatNotifySink > ComboBox > Edit
  $duv = [Dlg]::FindWindowEx($dlg, [IntPtr]::Zero, 'DUIViewWndClassName', $null)
  $dui = [Dlg]::FindWindowEx($duv, [IntPtr]::Zero, 'DirectUIHWND', $null)
  $sink = [IntPtr]::Zero
  do { $sink = [Dlg]::FindWindowEx($dui, $sink, 'FloatNotifySink', $null); if ($sink -ne [IntPtr]::Zero) { $cb = [Dlg]::FindWindowEx($sink, [IntPtr]::Zero, 'ComboBox', $null); if ($cb -ne [IntPtr]::Zero) { $edit = [Dlg]::FindWindowEx($cb, [IntPtr]::Zero, 'Edit', $null); break } } } while ($sink -ne [IntPtr]::Zero)
}
if ($edit -eq [IntPtr]::Zero) {
  # Ask UI Automation for the "File name" edit and use its native handle.
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($dlg)
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
  foreach ($e in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)) {
    if ($e.Current.AutomationId -in '1001', '1148' -or $e.Current.Name -match 'File name') { $edit = [IntPtr]$e.Current.NativeWindowHandle; if ($edit -ne [IntPtr]::Zero) { break } }
  }
}
"edit hwnd: $edit"
if ($edit -eq [IntPtr]::Zero) { throw "File name box not found; not pressing OK (the dialog would use its default path)." }
[void][Dlg]::SendMessage($edit, 0x000C, [IntPtr]::Zero, $Path)   # WM_SETTEXT
$sb = New-Object Text.StringBuilder 1024; [void][Dlg]::SendMessage($edit, 0x000D, [IntPtr]1024, $sb); "file name box: $sb"   # WM_GETTEXT (GetWindowText cannot read another process's control)
if ("$sb" -ne $Path) { throw "File name box reads '$sb', not '$Path'; not pressing OK." }
$ok = [Dlg]::GetDlgItem($dlg, 1)
[void][Dlg]::SendMessage($ok, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)   # BM_CLICK
"pressed OK"
