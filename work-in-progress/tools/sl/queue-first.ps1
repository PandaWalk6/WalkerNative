# (Engineer S1) Queues VICTORY_LINE_FIRST's runs once build line-2 is installed: the traced on-run with checks and
# captures, then the first quiet city pair (off, then on), each with th\machine.ps1 beside it. Labels in turn order.
param([string]$Build = 'line-2')
$runs = 'E:\crash\victory-scarlett-5080-runs'
$sl = "$runs\fault-sites\tools\sl"
# The build job (build.sh: build, install, then the unit test) must have ended with exit code 0.
while (-not (Select-String -Path "$sl\safe-build-2.txt" -Pattern 'safe-build: finished' -Quiet -ErrorAction SilentlyContinue)) { Start-Sleep 10 }
if (-not (Select-String -Path "$sl\safe-build-2.txt" -Pattern 'finished .*exit code 0\.' -Quiet) -or -not (Test-Path "$runs\$Build\victory.exe")) {
    Write-Host "build or unit test failed: nothing queued"; exit 1
}
$plan = @(
    @('sl-first-on-s-city', 'settings-sl-first-on-s-city.txt', 'LINE - engineer S1 (VICTORY_LINE_FIRST on, trace, checks, captures)'),
    @('sl-pair1-off-s-city', 'settings-sl-pair-off.txt', 'LINE - engineer S1 (pair 1, off)'),
    @('sl-pair1-on-s-city', 'settings-sl-pair-on.txt', 'LINE - engineer S1 (pair 1, VICTORY_LINE_FIRST on)')
)
foreach ($p in $plan) {
    $set = (Get-Content "$sl\$($p[1])" -Raw).Trim()
    Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$runs\fault-sites\tools\run.ps1", $p[0], '600', ('"' + $set + '"'), '-Build', $Build, '-Saves', 'bench-saves-city', '-ConsoleProfile', 'series-s', '-Who', ('"' + $p[2] + '"')) -RedirectStandardOutput "$sl\run-$($p[0]).out" | Out-Null
    Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$runs\fault-sites\tools\th\machine.ps1", '-Label', $p[0], '-Every', '60') | Out-Null
    Write-Host ("{0:HH:mm:ss} queued {1}" -f (Get-Date), $p[0])
    Start-Sleep 3
}
