# Is the ROG's backlight dimming locally? For each 0x2E value, measure a black and a white patch twice: with the rest of
# the screen black (-F) and with the rest of the screen showing a white window (bright surround). With local dimming
# off, black should not depend on the surround. Output: dimming-test.txt
param([int[]]$Values = @(0, 3))
$m = 'C:\Users\Will\Documents\msi-monitor-tools'; $d = $PSScriptRoot
$ccss = "$m\pg27aqn\ccss\ASUSTek_COMPUTER_INC_ROG_PG27AQN_sRGBmode__i1_Pro_2__a4b79ca9.ccss"
$ti = "$d\bw.ti1"
@('CTI1', '', 'DESCRIPTOR "black and white"', 'KEYWORD "COLOR_REP"', 'COLOR_REP "RGB"', '', 'NUMBER_OF_FIELDS 4', 'BEGIN_DATA_FORMAT', 'SAMPLE_ID RGB_R RGB_G RGB_B', 'END_DATA_FORMAT', '', 'NUMBER_OF_SETS 3', 'BEGIN_DATA', '1 0 0 0', '2 100 100 100', '3 0 0 0', 'END_DATA') | Set-Content $ti
function Measure-BW([string]$tag, [bool]$fill) {
    Copy-Item $ti "$d\$tag.ti1" -Force; $env:ARGYLL_NOT_INTERACTIVE = '1'
    $a = @('-d2', '-c1', '-X', $ccss, '-P', '0.5,0.5,0.6'); if ($fill) { $a += '-F' }
    "`n`n`n`n" | & dispread @a "$d\$tag" *>&1 | Out-Null
    $t = Get-Content "$d\$tag.ti3"; $abs = [double](((($t | Select-String 'LUMINANCE_XYZ_CDM2').Line -replace '.*"(.*)".*', '$1') -split ' ')[1])
    $i = [array]::IndexOf($t, 'BEGIN_DATA'); $y = $t[($i + 1)..($i + 3)] | ForEach-Object { [double](($_ -split '\s+' | Where-Object { $_ })[5]) / 100 * $abs }
    '{0,-26} black {1:N3} / {2:N3}  white {3:N1} cd/m2' -f $tag, $y[0], $y[2], $y[1]
}
foreach ($v in $Values) {
    & "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes '2E' -Set "2E=$v" | Out-Null; Start-Sleep -Seconds 4
    $rd = (& "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes '2E' | Select-String '^2E:').Line
    "== 0x2E=$v ($rd)" | Tee-Object -Append "$d\dimming-test.txt"
    Measure-BW "dim-2E$v-blackfill" $true | Tee-Object -Append "$d\dimming-test.txt"
    $w = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile', '-Command', "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; Add-Type 'using System.Runtime.InteropServices; public static class D9 { [DllImport(""user32.dll"")] public static extern bool SetProcessDPIAware(); }'; [void][D9]::SetProcessDPIAware(); `$f=New-Object System.Windows.Forms.Form; `$f.FormBorderStyle='None'; `$f.StartPosition='Manual'; `$f.TopMost=`$true; `$f.BackColor='White'; `$f.Bounds=New-Object System.Drawing.Rectangle (-2560),0,2560,1440; `$t=New-Object System.Windows.Forms.Timer; `$t.Interval=60000; `$t.Add_Tick({`$f.Close()}); `$t.Start(); [System.Windows.Forms.Application]::Run(`$f)")
    Start-Sleep -Seconds 3
    Measure-BW "dim-2E$v-whitesurround" $false | Tee-Object -Append "$d\dimming-test.txt"
    Stop-Process -Id $w.Id -ErrorAction SilentlyContinue
}

