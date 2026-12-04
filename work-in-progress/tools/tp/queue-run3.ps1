# queue-run3.ps1 (engineer TP1): after queue-run2.ps1 has queued tp-prof2-x-city (build tprof-2 made), queues
# tp-prof3-x-city behind it: the same build and meter with mimalloc's purge delay off (VICTORY_TPROF_PURGE_DELAY=-1)
# and no census: does the translating threads' kernel time (and the process's page faults) fall without the
# allocator giving memory back? Series X moving route, 420 s.
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
while (-not (Select-String -Path "$tools\tp\queue-run2.out" -Pattern 'queueing tp-prof2|the build failed' -Quiet -ErrorAction SilentlyContinue)) { Start-Sleep 30 }
if (Select-String -Path "$tools\tp\queue-run2.out" -Pattern 'the build failed' -Quiet) { Write-Host 'queue-run3: build 2 failed; nothing queued'; exit 3 }
Start-Sleep 60
Write-Host ("queue-run3: {0:HH:mm:ss} queueing tp-prof3-x-city" -f (Get-Date))
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\route-run.ps1" tp-prof3-x-city -Build tprof-2 -Seconds 420 -Extra 'VICTORY_TPROF=1;VICTORY_TPROF_PURGE_DELAY=-1;VICTORY_TPROF_CENSUS=0'
