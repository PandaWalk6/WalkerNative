# (Engineer I2) For int-audit-load-s-prison: once its bench folder exists, starts engineer TH's 10-job warm through
# safe-build (scratch cache with only TH's early-pipelines.txt book, so it does real work and touches nobody's cache);
# when the run's result.json appears, stops that warm (its victory.exe and wrappers). Log: loadrun.log beside this.
$root = 'E:\crash\victory-scarlett-5080-runs'
$label = 'int-audit-load-s-prison'
$log = Join-Path $PSScriptRoot 'loadrun.log'
$cache = "$root\i2-warm-cache"
function Say([string]$t) { Add-Content $log "$(Get-Date -Format HH:mm:ss) $t" }
New-Item -ItemType Directory -Force "$cache\pipelines" | Out-Null
Copy-Item "$root\candidate-5080-thin\cache\pipelines\early-pipelines.txt" "$cache\pipelines\" -Force
Say "waiting for bench-$label (cache $cache, book copied)"
while (-not (Test-Path "$root\bench-$label")) { Start-Sleep 5 }
Say "run started; starting the warm through safe-build"
$cmd = "powershell -File $root\fault-sites\tools\th\warm.ps1 -Build thin-4 -EnvFrom $root\bench-lead-city-warm\env.txt -Cache $cache -Add 'VICTORY_BIND_NATIVE=1' -Jobs 10"
$sb = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile -File $root\fault-sites\tools\safe-build.ps1 -Shell powershell `"$cmd`" -Who `"engineer I2 (load for $label)`"" -RedirectStandardOutput "$PSScriptRoot\loadrun-sb.out" -RedirectStandardError "$PSScriptRoot\loadrun-sb.err"
Say "safe-build pid $($sb.Id)"
while (-not (Test-Path "$root\bench-$label\result.json")) {
    Start-Sleep 5
    if ($sb.HasExited) { Say "safe-build exited by itself (code $($sb.ExitCode)) before the run ended"; break }
}
Say "run ended (or the warm ended first); stopping the warm"
$all = @(Get-CimInstance Win32_Process)
$roots = @($all | Where-Object { [string]$_.CommandLine -match [regex]::Escape('i2-warm-cache') } | ForEach-Object { $_.ProcessId })
$kill = New-Object System.Collections.Generic.List[int]
$todo = New-Object System.Collections.Generic.Queue[int]
foreach ($r in $roots) { $todo.Enqueue([int]$r) }
while ($todo.Count) { $x = $todo.Dequeue(); if ($kill.Contains($x)) { continue }; $kill.Add($x); foreach ($c in $all | Where-Object { $_.ParentProcessId -eq $x }) { $todo.Enqueue([int]$c.ProcessId) } }
foreach ($id in ($kill | Sort-Object -Descending)) { $p = $all | Where-Object { $_.ProcessId -eq $id } | Select-Object -First 1; Say "stopping pid $id $($p.Name)"; Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
if (-not $sb.HasExited) { Stop-Process -Id $sb.Id -Force -ErrorAction SilentlyContinue; Say "stopped safe-build pid $($sb.Id)" }
Start-Sleep 3
$left = @(Get-CimInstance Win32_Process | Where-Object { [string]$_.CommandLine -match [regex]::Escape('i2-warm-cache') }).Count
Say "done; processes with the scratch cache left: $left"
