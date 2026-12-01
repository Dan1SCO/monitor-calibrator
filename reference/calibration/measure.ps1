# Measure a patch set with the i1Display Pro through ArgyllCMS dispread, non-interactively.
# Usage: measure.ps1 -Patches <path to .ti1> -Out <basename for .ti1/.ti3> [-Ccss <file>] [-Display <Argyll number>]
# The colorimeter sits in the middle of that display (1 = MSI X50, 2 = ROG PG27AQN); dispread draws its patch there,
# with the rest of the screen black (-F) so every run sees the same picture level.
param([string]$Patches, [string]$Out, [string]$Ccss = "$PSScriptRoot\ced190579d103b5f0f4df6d25ad9f0f5.ccss", [int]$Display = 1)
Copy-Item $Patches "$Out.ti1" -Force
$env:ARGYLL_NOT_INTERACTIVE = '1'
"`n`n`n`n" | & dispread "-d$Display" -c1 -X $Ccss -Iw -P 0.5,0.5,1.5 -F $Out *>&1 | Set-Content "$Out.log"
if (-not (Test-Path "$Out.ti3")) { throw "dispread wrote no $Out.ti3; see $Out.log" }
