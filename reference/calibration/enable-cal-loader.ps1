# Turn on Windows' display calibration loader (colorcpl > Advanced > "Use Windows display calibration"), so the
# VCGT curve in each display's default profile is reloaded at logon and after the display wakes. Needs an elevated
# session (it writes HKLM\...\ICM\Calibration\CalibrationManagementEnabled).
Add-Type -Namespace Wcs -Name Api -MemberDefinition @'
[DllImport("mscms.dll", SetLastError = true)] public static extern bool WcsSetCalibrationManagementState(bool bIsEnabled);
[DllImport("mscms.dll", SetLastError = true)] public static extern bool WcsGetCalibrationManagementState(out bool pbIsEnabled);
'@
if (-not [Wcs.Api]::WcsSetCalibrationManagementState($true)) { throw "WcsSetCalibrationManagementState failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
$on = $false; [void][Wcs.Api]::WcsGetCalibrationManagementState([ref]$on)
"Windows calibration loader enabled: $on"
