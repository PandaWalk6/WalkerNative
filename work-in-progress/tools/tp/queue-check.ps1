# queue-check.ps1 (engineer TP1): builds tprof-4 (6b4489a: the root memo keyed by the heap's number, view signatures,
# tests; the purge delay follows VICTORY_AB) through safe-build, then queues tp-rvcheck-x-city: the owner's route with
# VICTORY_ROOT_MEMO=check, the told and card checks and captures. Series X city only.
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\safe-build.ps1" 'bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tprof-build.sh 4' -Who TP1 *> "$tools\tprof-safe-build-4.out"
if ($LASTEXITCODE -ne 0 -or -not (Test-Path 'E:\crash\victory-scarlett-5080-runs\tprof-4\victory.exe')) { Write-Host "queue-check: build 4 failed ($LASTEXITCODE)"; exit 3 }
if (Select-String -Path "$tools\tprof-test.log" -Pattern 'FAILED|panicked' -Quiet) { Write-Host 'queue-check: a unit test failed; nothing queued'; exit 4 }
$check = 'VICTORY_ROOT_MEMO=check;VICTORY_REMOVED_EVERY=32;VICTORY_TPROF=1;VICTORY_TPROF_CENSUS=0;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_CAPTURE=captures-tp-rvcheck-x-city'
Write-Host ("queue-check: {0:HH:mm:ss} queueing tp-rvcheck-x-city" -f (Get-Date))
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\route-run.ps1" tp-rvcheck-x-city -Build tprof-4 -Seconds 600 -Extra $check
