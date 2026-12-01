# Refine the sRGB dark-room calibration from its current state (dispcal -u), with Windows' calibration loader switched
# off for the run so it cannot reload the installed curve over dispcal's test curves, then install and re-enable it.
# Keeps a copy of the previous .cal/.icm as <name>.before-refine-<n>.*.
param([string]$Name = 'x50-srgb-bt1886')
$d = $PSScriptRoot
Add-Type -Namespace Wcs -Name Api2 -MemberDefinition '[DllImport("mscms.dll")] public static extern bool WcsSetCalibrationManagementState(bool on);'
$n = 1; while (Test-Path "$d\$Name.before-refine-$n.cal") { $n++ }
Copy-Item "$d\$Name.cal" "$d\$Name.before-refine-$n.cal"; Copy-Item "$d\$Name.icm" "$d\$Name.before-refine-$n.icm"
[void][Wcs.Api2]::WcsSetCalibrationManagementState($false)
try {
    $env:ARGYLL_NOT_INTERACTIVE = '1'
    $argv = @('-v', '-d1', '-c1', '-X', "$d\ced190579d103b5f0f4df6d25ad9f0f5.ccss", '-Iw', '-P', '0.5,0.5,1.5', '-m', '-qm', '-u', "$d\$Name")
    "`n`n`n`n`n`n" | & dispcal @argv *>&1 | Where-Object { $_ -notmatch '^patch' } | Set-Content "$d\$Name.refine-$n.log"
    # dispcal -u rewrites only the .cal; iccvcgt -i puts the new curve into the vcgt of a new profile, which is then
    # installed. (applycal is the wrong tool: it bakes the calibration into the profile's TRCs.)
    & iccvcgt -v -i "$d\$Name.before-refine-$n.icm" "$d\$Name.cal" "$d\$Name-r$n.icm" 2>&1
    & dispwin -d1 -I "$d\$Name-r$n.icm" 2>&1
} finally { [void][Wcs.Api2]::WcsSetCalibrationManagementState($true) }
& dispwin -d1 -V "$d\$Name.cal" 2>&1
Get-Content "$d\$Name.refine-$n.log" | Select-String 'error|drift|Written|Updated' | Select-Object -Last 8
