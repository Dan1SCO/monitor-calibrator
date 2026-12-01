# Print white and primaries xy from a measured .ti3 (absolute luminance from LUMINANCE_XYZ_CDM2).
param([string]$Meas)
$lines = Get-Content "$Meas.ti3"
$abs = ($lines | Select-String 'LUMINANCE_XYZ_CDM2 "([\d.]+) ([\d.]+) ([\d.]+)"').Matches[0].Groups[2].Value
$fmt = ($lines[($lines.IndexOf('BEGIN_DATA_FORMAT') + 1)]).Trim() -split '\s+'
$s = $lines.IndexOf('BEGIN_DATA') + 1; $e = $lines.IndexOf('END_DATA') - 1
foreach ($l in $lines[$s..$e]) {
    $v = $l.Trim() -split '\s+'; $o = @{}; for ($i = 0; $i -lt $fmt.Count; $i++) { $o[$fmt[$i]] = [double]$v[$i] }
    $name = switch ("$($o.RGB_R),$($o.RGB_G),$($o.RGB_B)") { '100,100,100' { 'white' } '100,0,0' { 'red' } '0,100,0' { 'green' } '0,0,100' { 'blue' } default { $null } }
    if ($name) { $sum = $o.XYZ_X + $o.XYZ_Y + $o.XYZ_Z; "{0,-5} xy {1:N4},{2:N4}  Y {3:N1} cd/m2" -f $name, ($o.XYZ_X / $sum), ($o.XYZ_Y / $sum), ($o.XYZ_Y * [double]$abs / 100) }
}
