# queue-check2.ps1 (engineer TP1): build tprof-4 is made (06d2242, 15 unit tests ok); queues tp-rvcheck-x-city (the
# owner's route, VICTORY_ROOT_MEMO=check, told and card checks, captures) and, a minute later, tp-tb-memo2-x-city
# (TB1's bench at route 150 s, VICTORY_ROOT_MEMO paired loop by loop: the net figure with the kept-slot blocks).
# (queue-check.ps1 stopped on "0 failed" in the test summary: Select-String is not case-sensitive.)
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$check = 'VICTORY_ROOT_MEMO=check;VICTORY_REMOVED_EVERY=32;VICTORY_TPROF=1;VICTORY_TPROF_CENSUS=0;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_CAPTURE=captures-tp-rvcheck-x-city'
$bench = 'VICTORY_TBENCH=150;VICTORY_AB=10,VICTORY_ROOT_MEMO;VICTORY_ROOT_MEMO=1;VICTORY_TPROF=1;VICTORY_TPROF_CENSUS=0'
Write-Host ("queue-check2: {0:HH:mm:ss} queueing tp-rvcheck-x-city" -f (Get-Date))
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$tools\route-run.ps1", 'tp-rvcheck-x-city', '-Build', 'tprof-4', '-Seconds', '600', '-Extra', ('"' + $check + '"')) -RedirectStandardOutput "$tools\tp\run-tp-rvcheck.out"
Start-Sleep 60
Write-Host ("queue-check2: {0:HH:mm:ss} queueing tp-tb-memo2-x-city" -f (Get-Date))
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$tools\route-run.ps1", 'tp-tb-memo2-x-city', '-Build', 'tprof-4', '-Seconds', '300', '-Extra', ('"' + $bench + '"')) -RedirectStandardOutput "$tools\tp\run-tp-tb-memo2.out"
