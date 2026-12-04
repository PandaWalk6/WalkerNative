# prof-during-tp.ps1 (engineer TP1, from tools\th\prof-during.ps1): samples the translating threads of a test of mine
# while it runs (tp\thinprof_tp.py: stacks at ~125 Hz a thread, GetThreadTimes, context switches, the process's page
# faults), from -After seconds after the bench folder was made, for -Seconds seconds. It is that test's one defined
# load; start it ONLY through safe-build.ps1 -BesideLabel <label> -Shell powershell.
param([Parameter(Mandatory)][string]$Label, [int]$After = 240, [int]$Seconds = 90, [Parameter(Mandatory)][string]$Out)
$dir = "E:\crash\victory-scarlett-5080-runs\bench-$Label"
while (-not (Test-Path "$dir\game.pid")) { Start-Sleep 2 }
$made = (Get-Item $dir).CreationTime
$gamePid = [int](Get-Content "$dir\game.pid" -TotalCount 1)
$wait = ($made.AddSeconds($After) - (Get-Date)).TotalSeconds
if ($wait -gt 0) { Start-Sleep -Seconds ([int]$wait) }
if (-not (Get-Process -Id $gamePid -ErrorAction SilentlyContinue)) { Write-Host "prof-during-tp: game $gamePid is gone"; exit 2 }
Write-Host ("prof-during-tp: sampling pid {0} for {1} s from {2:HH:mm:ss} ({3:N0} s after the bench began)" -f $gamePid, $Seconds, (Get-Date), ((Get-Date) - $made).TotalSeconds)
& python E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tp\thinprof_tp.py $gamePid $Seconds $Out
exit $LASTEXITCODE
