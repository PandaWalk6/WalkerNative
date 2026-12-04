# queue-run2.ps1 (engineer TP1): builds tprof-2 (commit 68613b1: the census by what the tables hold) through
# safe-build, then queues tp-prof2-x-city on the owner's moving route (Series X city, 420 s): the meter alone, no
# trace and no sampler beside it (clean timing; the census of repeats by content).
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\safe-build.ps1" 'bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tprof-build.sh 2' -Who TP1 *> "$tools\tprof-safe-build-2.out"
if ($LASTEXITCODE -ne 0 -or -not (Test-Path 'E:\crash\victory-scarlett-5080-runs\tprof-2\victory.exe')) {
    Write-Host "queue-run2: the build failed (exit $LASTEXITCODE); nothing queued"; exit 3
}
Write-Host ("queue-run2: {0:HH:mm:ss} queueing tp-prof2-x-city" -f (Get-Date))
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\route-run.ps1" tp-prof2-x-city -Build tprof-2 -Seconds 420 -Extra 'VICTORY_TPROF=1'
