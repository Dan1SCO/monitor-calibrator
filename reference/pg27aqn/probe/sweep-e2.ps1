# Step VCP 0xE2 on the ROG PG27AQN through values and record, for each: the monitor's own settings over DDC and a
# colorimeter reading (white, black, greys, primaries). Leaves 0xE2 at the last value. Output: sweep-e2.txt.
param([int[]]$Values = @(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 94))
$m = 'C:\Users\Will\Documents\msi-monitor-tools'; $d = $PSScriptRoot
foreach ($v in $Values) {
    & "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes 'E2' -Set "E2=$v" | Out-Null
    Start-Sleep -Seconds 4
    $st = (& "$m\ddc.ps1" -Display '\\.\DISPLAY2' -NoCaps -Codes '10,12,14,16,18,1A,2E,72,8A,E2,E3,E6' | Select-String '^[0-9A-F]{2}:' | ForEach-Object { $_.Line -replace ' max=\d+', '' }) -join '  '
    "== E2=$v  $st" | Tee-Object -Append "$d\sweep-e2.txt"
    & "$d\probe.ps1" -Code E2 -Value $v -Keep -Settle 1 | Select-Object -Skip 1 | Tee-Object -Append "$d\sweep-e2.txt"
}
