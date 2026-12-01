# Rename and reorder PushFPS presets from rename-map.json. Whole record lines are moved and only the leading quoted name
# is replaced; every other value is left as it is (the record contents are not decoded well enough to edit).
# PushFPS must be closed. Keeps the file's line endings, encoding, header, and the line-2 record count; updates the
# startup-default name on line 2 and the preset name in ui-session.v1. Writes a timestamped backup first.
param([string]$Map = "$PSScriptRoot\rename-map.json", [string]$UserData = 'C:\Users\Will\AppData\Local\Programs\PushFPS\runtime_local\user-data-2.0.0')
if (Get-Process PushFPS -ErrorAction SilentlyContinue) { throw 'Close PushFPS first.' }
$lib = Join-Path $UserData 'presets.v1.output-controls'; $ui = Join-Path $UserData 'ui-session.v1'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
Copy-Item $lib "$PSScriptRoot\presets.v1.output-controls.$stamp.bak"; Copy-Item $ui "$PSScriptRoot\ui-session.v1.$stamp.bak"
$bytes = [IO.File]::ReadAllBytes($lib)
$bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
$text = [Text.UTF8Encoding]::new($false).GetString($bytes, $(if ($bom) { 3 } else { 0 }), $bytes.Length - $(if ($bom) { 3 } else { 0 }))
$nl = if ($text.Contains("`r`n")) { "`r`n" } else { "`n" }
$trail = $text.EndsWith($nl)
$lines = $text.TrimEnd("`r", "`n") -split [regex]::Escape($nl)
$pairs = (Get-Content $Map -Raw | ConvertFrom-Json).order
$rename = @{}; foreach ($p in $pairs) { $rename[$p[0]] = $p[1] }
function Get-Name($l) { if ($l -match '^"((?:[^"\\]|\\.)*)"') { $Matches[1] -replace '\\(.)', '$1' } }
function Set-Name($l, $n) { $q = '"' + ($n -replace '\\', '\\' -replace '"', '\"') + '"'; $q + $l.Substring(($l | Select-String '^"((?:[^"\\]|\\.)*)"').Matches[0].Length) }
$records = $lines[2..($lines.Count - 1)]
$byName = @{}; foreach ($r in $records) { $byName[(Get-Name $r)] = $r }
$out = New-Object System.Collections.Generic.List[string]
foreach ($p in $pairs) { if ($byName.ContainsKey($p[0])) { $out.Add((Set-Name $byName[$p[0]] $p[1])); $byName.Remove($p[0]) } }
foreach ($r in $records) { if ($byName.ContainsKey((Get-Name $r))) { $out.Add($r) } }   # unlisted presets keep their order, after
if ($out.Count -ne $records.Count) { throw "record count changed: $($records.Count) -> $($out.Count)" }
$newNames = $out | ForEach-Object { Get-Name $_ }
if (($newNames | Group-Object | Where-Object Count -gt 1)) { throw 'duplicate names after rename' }
if (($newNames | Where-Object { $_.Length -lt 1 -or $_.Length -gt 48 })) { throw 'a name is outside 1-48 characters' }
# Line 2: "<startup default>" <count>
$def = Get-Name $lines[1]; $newDef = if ($rename.ContainsKey($def)) { $rename[$def] } else { $def }
$line2 = (Set-Name $lines[1] $newDef)
$result = (@($lines[0], $line2) + $out) -join $nl; if ($trail) { $result += $nl }
$enc = [Text.UTF8Encoding]::new($bom); [IO.File]::WriteAllText($lib, $result, $enc)
# ui-session.v1 names the last preset in a quoted field
$uiText = [IO.File]::ReadAllText($ui)
foreach ($p in $pairs) { $uiText = $uiText.Replace('"' + $p[0] + '"', '"' + $p[1] + '"') }
[IO.File]::WriteAllText($ui, $uiText, [Text.UTF8Encoding]::new($false))
"renamed $($out.Count) presets; startup default: $newDef"
$newNames | ForEach-Object { "  $_" }
