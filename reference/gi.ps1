# Helpers for driving MSI Gaming Intelligence (GI) through UI Automation. Dot-source it.
# FindAll/FindFirst return nothing on GI's window, so everything walks the control view by hand.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, WindowsBase, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Collections.Generic;
public static class W {
  public delegate bool EWP(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EWP cb, IntPtr p);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  public struct RECT { public int l, t, r, b; }
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(80); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  public static List<string> List(uint pid) {
    var o = new List<string>();
    EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (q == pid) { var t = new StringBuilder(256); var c = new StringBuilder(256); GetWindowText(h, t, 256); GetClassName(h, c, 256); RECT r; GetWindowRect(h, out r);
      o.Add(String.Format("{0}|{1}|{2}|{3}|{4},{5},{6},{7}", h.ToInt64(), IsWindowVisible(h), t, c, r.l, r.t, r.r, r.b)); } return true; }, IntPtr.Zero);
    return o;
  }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr]-4)   # physical pixels, matching UIA rectangles
$A = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$Walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
$DdcScript = 'C:\Users\Will\Documents\msi-monitor-tools\ddc.ps1'
$Modes = 'Eco', 'User', 'Premium Color', 'FPS', 'Racing', 'RTS', 'RPG', 'Black-White', 'sRGB', 'Adobe RGB', 'Display P3'   # ModeCombobox order, read from screen
$ColourTemps = '5000K', '6500K', '7500K', '9300K', '10000K', 'Customize'                                                 # ColorTemperatureCombobox order, read from screen

function Get-WinHandle {
    $p = Get-Process GamingIntelligence | Select-Object -First 1
    $line = [W]::List($p.Id) | Where-Object { $_ -match '\|Gaming Intelligence\|HwndWrapper' } | Select-Object -First 1
    [IntPtr][long]($line.Split('|')[0])
}
function Get-Win { $A::FromHandle((Get-WinHandle)) }

function Get-Children($e, $type) {
    $o = New-Object System.Collections.Generic.List[object]; $seen = @{}
    $ch = $Walker.GetFirstChild($e)
    while ($ch) { $k = ($ch.GetRuntimeId() -join '.'); if (-not $seen[$k]) { $seen[$k] = 1; if (-not $type -or $ch.Current.ControlType -eq $type) { $o.Add($ch) } }; $ch = $Walker.GetNextSibling($ch) }
    $o
}

function Get-AllEls($root = (Get-Win)) {
    $list = New-Object System.Collections.Generic.List[object]
    $stack = New-Object System.Collections.Stack
    $stack.Push($root)
    while ($stack.Count) {
        $n = $stack.Pop()
        $kids = Get-Children $n
        for ($i = $kids.Count - 1; $i -ge 0; $i--) { $stack.Push($kids[$i]) }
        if ($n -ne $root) { $list.Add($n) }
    }
    $list
}

function Find-Id([string]$id, $root = (Get-Win)) {
    foreach ($e in (Get-AllEls $root)) { if ($e.Current.AutomationId -eq $id) { return $e } }
    $null
}

function Get-ItemText($item) {
    if (-not $item) { return '' }
    $n = $item.Current.Name
    if ($n -and $n -notmatch '^(GamingMonitor|System)\.') { return $n }
    foreach ($d in (Get-AllEls $item)) { if ($d.Current.ControlType -eq $CT::Text -and $d.Current.Name) { return $d.Current.Name } }
    $n
}

function Get-ElValue($e) {
    $o = $null
    if ($e.Current.ControlType -eq $CT::ComboBox -or $e.Current.ControlType -eq $CT::List) {
        $sp = $e.GetCurrentPattern([System.Windows.Automation.SelectionPattern]::Pattern)
        return "sel=" + (($sp.Current.GetSelection() | ForEach-Object { Get-ItemText $_ }) -join ';')
    }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$o)) { return "toggle=" + $o.Current.ToggleState }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern, [ref]$o)) { return "range=" + $o.Current.Value + " [" + $o.Current.Minimum + ".." + $o.Current.Maximum + "]" }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$o)) { return "selected=" + $o.Current.IsSelected }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$o)) { return "value=" + $o.Current.Value }
    ''
}

function Get-Val([string]$id) {
    $e = Find-Id $id
    if (-not $e) { return '<missing>' }
    $v = Get-ElValue $e
    if (-not $e.Current.IsEnabled) { $v += ' (greyed)' }
    $v
}

function Invoke-ClickEl($el) {
    $li = $Walker.GetParent($el); $o = $null
    if ($li -and $li.TryGetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern, [ref]$o)) { $o.ScrollIntoView(); Start-Sleep -Milliseconds 400 }
    $r = $el.Current.BoundingRectangle
    [W]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2))
}

# Combo whose items carry no text: open it with a real click so its items exist, then work by index.
function Get-ComboIndex([string]$id) {
    $cb = Find-Id $id
    $items = $null
    for ($try = 0; $try -lt 3 -and -not $items; $try++) {   # the dropdown's items only exist once it has rendered open
        Invoke-ClickEl $cb; Start-Sleep -Milliseconds (800 + 700 * $try)
        $items = Get-Children $cb $CT::ListItem
        if (-not $items) { try { $cb.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}; Start-Sleep -Milliseconds 300 }
    }
    $sel = 0..($items.Count - 1) | Where-Object { $items[$_].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected }
    $cb.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse(); Start-Sleep -Milliseconds 300
    $sel
}
function Set-ComboIndex([string]$id, [int]$index) {
    $cb = Find-Id $id
    if (-not $cb.Current.IsEnabled) { return 'greyed' }
    $items = $null
    for ($try = 0; $try -lt 3 -and -not $items; $try++) {
        Invoke-ClickEl $cb; Start-Sleep -Milliseconds (800 + 700 * $try)
        $items = Get-Children $cb $CT::ListItem
        if (-not $items) { try { $cb.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}; Start-Sleep -Milliseconds 300 }
    }
    if (-not $items) { return 'dropdown did not open' }
    $items[$index].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 300
    try { $cb.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}
    Start-Sleep -Milliseconds 1500
    'ok'
}

function Set-Toggle([string]$id, [bool]$on) {
    $e = Find-Id $id; if (-not $e) { return "missing" }
    if (-not $e.Current.IsEnabled) { return "greyed" }
    $p = $e.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $want = if ($on) { 'On' } else { 'Off' }
    if ("$($p.Current.ToggleState)" -ne $want) { $p.Toggle(); Start-Sleep -Milliseconds 1500 }
    "" + (Find-Id $id).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState
}

function Set-Combo([string]$id, [string]$text) {
    $e = Find-Id $id; if (-not $e) { return "missing" }
    if (-not $e.Current.IsEnabled) { return "greyed" }
    $ec = $e.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $ec.Expand(); Start-Sleep -Milliseconds 400
    $items = Get-Children $e $CT::ListItem
    $hit = $null; foreach ($i in $items) { if ((Get-ItemText $i) -eq $text) { $hit = $i } }
    if (-not $hit) { try { $ec.Collapse() } catch {}; return "no option '$text'" }
    $hit.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 300; try { $ec.Collapse() } catch {}
    Start-Sleep -Milliseconds 1500
    Get-Val $id
}

# Picture sliders in screen order: Brightness, Contrast, Sharpness, Saturation, R, G, B, C, M, Y.
$SliderNames = 'Brightness', 'Contrast', 'Sharpness', 'Saturation', 'Six-Axis R', 'Six-Axis G', 'Six-Axis B', 'Six-Axis C', 'Six-Axis M', 'Six-Axis Y'
function Get-Sliders { @(Get-AllEls | Where-Object { $_.Current.ControlType -eq $CT::Slider }) }
function Get-SliderState {
    $s = Get-Sliders
    for ($i = 0; $i -lt $s.Count -and $i -lt $SliderNames.Count; $i++) {
        $rv = $s[$i].GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern)
        [pscustomobject]@{ Name = $SliderNames[$i]; Value = $rv.Current.Value; Enabled = $s[$i].Current.IsEnabled }
    }
}
function Set-Slider([string]$name, [double]$value) {
    $s = Get-Sliders; $i = [array]::IndexOf($SliderNames, $name); $el = $s[$i]
    if (-not $el.Current.IsEnabled) { return 'greyed' }
    $rv = $el.GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern)
    if ($rv.Current.Value -ne $value) { $rv.SetValue($value); Start-Sleep -Milliseconds 1200 }
    'ok'
}

function Get-Ddc { pwsh -NoProfile -File $DdcScript }

function Save-Shot([string]$Out, [int]$X, [int]$Y, [int]$Wd, [int]$Ht) {
    $b = New-Object Drawing.Bitmap $Wd, $Ht
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($X, $Y, 0, 0, (New-Object Drawing.Size $Wd, $Ht))
    $b.Save($Out, [Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $b.Dispose()
}

function Get-GIDump {
    foreach ($e in (Get-AllEls)) {
        $cu = $e.Current; $t = $cu.ControlType.ProgrammaticName.Replace('ControlType.', '')
        if ($t -in 'Edit', 'Thumb', 'ListItem' -or $cu.ClassName -eq 'RepeatButton') { continue }
        if ($t -eq 'Text') { if ($cu.Name -and $cu.AutomationId -ne 'text' -and $cu.AutomationId -ne 'btnText' -and $cu.Name -notmatch '^\d+$') { "  # $($cu.Name)" }; continue }
        if ($t -eq 'RadioButton' -and -not $cu.Name) { continue }
        "{0} name='{1}' id='{2}' = {3}{4}" -f $t, $cu.Name, $cu.AutomationId, (Get-ElValue $e), $(if (-not $cu.IsEnabled) { ' (greyed)' } else { '' })
    }
}

