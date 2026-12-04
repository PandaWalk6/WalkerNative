# queue-bench2.ps1 (engineer TP1): after queue-check.ps1 has queued tp-rvcheck-x-city on build tprof-4, queues
# tp-tb-memo2-x-city behind it: TB1's frozen-frame bench at route 150 s, VICTORY_ROOT_MEMO paired loop by loop, on
# build 4 (kept slots from blocks of 2,048): the memo's net figure. Series X city only.
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
while (-not (Select-String -Path "$tools\tp\queue-check.out" -Pattern 'queueing tp-rvcheck|failed' -Quiet -ErrorAction SilentlyContinue)) { Start-Sleep 30 }
if (Select-String -Path "$tools\tp\queue-check.out" -Pattern 'failed' -Quiet) { Write-Host 'queue-bench2: build 4 failed; nothing queued'; exit 3 }
Start-Sleep 60
$bench = 'VICTORY_TBENCH=150;VICTORY_AB=10,VICTORY_ROOT_MEMO;VICTORY_ROOT_MEMO=1;VICTORY_TPROF=1;VICTORY_TPROF_CENSUS=0'
Write-Host ("queue-bench2: {0:HH:mm:ss} queueing tp-tb-memo2-x-city" -f (Get-Date))
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\route-run.ps1" tp-tb-memo2-x-city -Build tprof-4 -Seconds 300 -Extra $bench
