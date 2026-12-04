# T6 (kept by T7): the checks of a finished tx- run: completion, left-out hooks, ERROR lines, the told/card checks, the textures-told WARN lines. Usage: powershell -File tx-check-run.ps1 <label>
param([string]$Label)
$d = "E:\crash\victory-scarlett-5080-runs\bench-$Label"
$f = "$d\stderr.log"
"== $Label"
if (Test-Path "$d\result.json") { $r = Get-Content "$d\result.json" -Raw | ConvertFrom-Json; "complete $($r.complete) exit $($r.game_exit_code) forced $($r.forced_shutdown) scene_at $($r.scene_at) fps $($r.fps) frame_ms $($r.frame_ms) exe $($r.executable)" } else { 'no result.json' }
"left out hook lines: " + @(Select-String -Path $f -Pattern 'left out hook').Count
Select-String -Path $f -Pattern 'left out hook' | Select-Object -First 5 | ForEach-Object { $_.Line.Substring(0, [Math]::Min(300, $_.Line.Length)) }
"ERROR lines: " + @(Select-String -Path $f -CaseSensitive -Pattern '^\S+\s+ERROR').Count
Select-String -Path $f -CaseSensitive -Pattern '^\S+\s+ERROR' | Select-Object -First 10 | ForEach-Object { $_.Line.Substring(0, [Math]::Min(400, $_.Line.Length)) }
$told = @(Select-String -Path $f -Pattern 'told check \(VICTORY_TOLD_CHECK' | ForEach-Object { [int64]([regex]::Match($_.Line, 'stale ranges (\d+)').Groups[1].Value) })
if ($told.Count) { "told check windows $($told.Count), stale>0 in " + @($told | Where-Object { $_ -gt 0 }).Count }
$bug = @(Select-String -Path $f -Pattern 'card check \(VICTORY_CARD_CHECK' | ForEach-Object { $m = [regex]::Match($_.Line, 'THE BUG, 0 is the goal\) (\d+)'); if ($m.Success) { [int64]$m.Groups[1].Value } })
$bug2 = @(Select-String -Path $f -Pattern 'THE BUG, 0 is the goal\) (\d+)' | ForEach-Object { [int64]([regex]::Match($_.Line, 'THE BUG, 0 is the goal\) (\d+)').Groups[1].Value) })
"THE BUG lines $($bug2.Count), non-zero " + @($bug2 | Where-Object { $_ -gt 0 }).Count
$net = @(Select-String -Path $f -Pattern 'safety net [0-9.]+ \([0-9.]+ MiB\) FOUND (\d+)' | ForEach-Object { [int64]([regex]::Match($_.Line, 'FOUND (\d+)').Groups[1].Value) })
if ($net.Count) { "textures told lines $($net.Count), net FOUND>0 in " + @($net | Where-Object { $_ -gt 0 }).Count }
$tl = @(Select-String -Path $f -Pattern 'textures told \(VICTORY_TEX_TOLD, engineer T\)')
"UNTOLD>0 lines: " + @($tl | Where-Object { $_.Line -match 'UNTOLD (\d+\.\d+)' -and [double]$Matches[1] -gt 0 }).Count + ", CHANGED>0 lines: " + @($tl | Where-Object { $_.Line -match 'CHANGED (\d+\.\d+)' -and [double]$Matches[1] -gt 0 }).Count
"same-bytes wrong (sum): " + (($tl | ForEach-Object { [int]([regex]::Match($_.Line, 'of them wrong (\d+)').Groups[1].Value) }) | Measure-Object -Sum).Sum
"held bytes gone by note, UNTOLD (sum): " + (($tl | ForEach-Object { [int]([regex]::Match($_.Line, 'by their note: told \d+, UNTOLD (\d+)').Groups[1].Value) }) | Measure-Object -Sum).Sum
"bake looks WRONG (sum): " + (($tl | ForEach-Object { [int]([regex]::Match($_.Line, 'unwritten [0-9.]+, of them WRONG (\d+)').Groups[1].Value) }) | Measure-Object -Sum).Sum
"audit STALE (sum): " + (($tl | ForEach-Object { [int]([regex]::Match($_.Line, 'audit of the passed over [0-9.]+, STALE (\d+)').Groups[1].Value) }) | Measure-Object -Sum).Sum
"audit WARN lines (passed over, stale): " + @(Select-String -Path $f -Pattern 'a texture the tells PASS OVER').Count
"watched-page lines: watch " + @(Select-String -Path $f -Pattern 'the page is watched from now on').Count + ", CHANGED " + @(Select-String -Path $f -Pattern 'a watched page CHANGED').Count + ", CPU wrote " + @(Select-String -Path $f -Pattern 'wrote a watched page').Count + ", tells " + @(Select-String -Path $f -Pattern 'a tell over a watched page').Count
"named WARN lines (tells said the same, digest differs): " + @(Select-String -Path $f -Pattern 'the tells said the same, the digest differs').Count
"noted-untold WARN lines: " + @(Select-String -Path $f -Pattern 'NO TELL since the read').Count
