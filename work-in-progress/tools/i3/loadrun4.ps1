# (Engineer I3, from I2's loadrun2.ps1) For int-pic-full4-load-s-prison: once its bench folder exists, starts engineer
# TH's 10-job warm through safe-build against a scratch cache (i3-warm-cache: only copies of TH's books
# early-pipelines.txt, known-pipelines.bin, known-shaders.bin, host-pipelines.bin, no translations, no warm-done.txt,
# so it translates and makes everything and touches nobody's cache) - the same load as int-audit-load-s-prison;
# when the run's result.json appears, stops that warm (its victory.exe and wrappers). Log: loadrun4.log beside this.
# Another run: -Label <label> -Cache <a fresh scratch cache folder name under the runs root, holding only the four
# books in pipelines\> (e.g. i3-warm-cache2 for int-marks-load-s-prison); its log is loadrun4-<label>.log.
param([string]$Label = 'int-pic-full4-load-s-prison', [string]$Cache = 'i3-warm-cache')
$root = 'E:\crash\victory-scarlett-5080-runs'
$log = if ($Label -eq 'int-pic-full4-load-s-prison') { Join-Path $PSScriptRoot 'loadrun4.log' } else { Join-Path $PSScriptRoot "loadrun4-$Label.log" }
$cache = "$root\$Cache"
function Say([string]$t) { Add-Content $log "$(Get-Date -Format HH:mm:ss) $t" }
foreach ($f in 'early-pipelines.txt', 'known-pipelines.bin', 'known-shaders.bin', 'host-pipelines.bin') {
    if (-not (Test-Path "$cache\pipelines\$f")) { Say "MISSING $cache\pipelines\$f - not starting"; exit 2 }
}
foreach ($f in 'warm-done.txt', 'warm-bad.txt', 'slow-pipelines.txt') { if (Test-Path "$cache\pipelines\$f") { Say "MISSING-CLEAN: $f is in the scratch cache - not starting"; exit 2 } }
if (Test-Path "$cache\shaders") { Say "the scratch cache has translations already - not starting"; exit 2 }
Say "waiting for bench-$Label (cache $cache, books copied, no translations)"
while (-not (Test-Path "$root\bench-$Label")) { Start-Sleep 2 }
Say "run started; starting the warm through safe-build"
$cmd = "powershell -File $root\fault-sites\tools\th\warm.ps1 -Build thin-4 -EnvFrom $root\bench-lead-city-warm\env.txt -Cache $cache -Add 'VICTORY_BIND_NATIVE=1' -Jobs 10"
$sb = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile -File $root\fault-sites\tools\safe-build.ps1 -Shell powershell -BesideLabel $Label `"$cmd`" -Who `"engineer I3 (load for $Label)`"" -RedirectStandardOutput "$PSScriptRoot\loadrun4-sb.out" -RedirectStandardError "$PSScriptRoot\loadrun4-sb.err"
Say "safe-build pid $($sb.Id)"
while (-not (Test-Path "$root\bench-$Label\result.json")) {
    Start-Sleep 5
    if ($sb.HasExited) { Say "safe-build exited by itself (code $($sb.ExitCode)) before the run ended"; break }
}
Say "run ended (or the warm ended first); stopping the warm"
$all = @(Get-CimInstance Win32_Process)
# (I4, lead's fix) Only THIS run's warm: its own safe-build and the processes naming this run's cache path exactly
# (followed by a separator, quote, space or the end: 'i3-warm-cache' must not match 'i3-warm-cache2'), with children.
$mine = [regex]::Escape($cache) + '(?=[\\/"'' ]|$)'
$roots = @(@($all | Where-Object { $_.ProcessId -ne $PID -and [string]$_.CommandLine -match $mine } | ForEach-Object { $_.ProcessId }) + $sb.Id)
$kill = New-Object System.Collections.Generic.List[int]
$todo = New-Object System.Collections.Generic.Queue[int]
foreach ($r in $roots) { $todo.Enqueue([int]$r) }
while ($todo.Count) { $x = $todo.Dequeue(); if ($kill.Contains($x)) { continue }; $kill.Add($x); foreach ($c in $all | Where-Object { $_.ParentProcessId -eq $x }) { $todo.Enqueue([int]$c.ProcessId) } }
foreach ($id in ($kill | Sort-Object -Descending)) { $p = $all | Where-Object { $_.ProcessId -eq $id } | Select-Object -First 1; Say "stopping pid $id $($p.Name)"; Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
if (-not $sb.HasExited) { Stop-Process -Id $sb.Id -Force -ErrorAction SilentlyContinue; Say "stopped safe-build pid $($sb.Id)" }
Start-Sleep 3
$left = @(Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and [string]$_.CommandLine -match $mine }).Count
Say "done; processes with the scratch cache left: $left"
