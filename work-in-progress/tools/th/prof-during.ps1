# Engineer TH: samples the THIN threads of a bench run of mine while it runs (thinprof.py), from -After seconds after
# the bench folder was made, for -Seconds seconds. Start it through safe-build.ps1 -Shell powershell at that run's start.
param([string]$Label, [int]$After = 170, [int]$Seconds = 60, [string]$Out)
$dir = "E:\crash\victory-scarlett-5080-runs\bench-$Label"
while (-not (Test-Path "$dir\game.pid")) { Start-Sleep 2 }
$made = (Get-Item $dir).CreationTime
$gamePid = [int](Get-Content "$dir\game.pid" -TotalCount 1)
$wait = ($made.AddSeconds($After) - (Get-Date)).TotalSeconds
if ($wait -gt 0) { Start-Sleep -Seconds ([int]$wait) }
if (-not (Get-Process -Id $gamePid -ErrorAction SilentlyContinue)) { Write-Host "prof-during: game $gamePid is gone"; exit 2 }
Write-Host ("prof-during: sampling pid {0} for {1} s from {2:HH:mm:ss} ({3:N0} s after the bench began)" -f $gamePid, $Seconds, (Get-Date), ((Get-Date) - $made).TotalSeconds)
& python E:\crash\victory-scarlett-5080-runs\fault-sites\tools\thinprof.py $gamePid $Seconds $Out
exit $LASTEXITCODE
