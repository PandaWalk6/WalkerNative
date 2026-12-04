# queue-memo.ps1 (engineer TP1): once build tprof-3 is made (3565538: VICTORY_ROOT_MEMO, VICTORY_REMOVED_EVERY), queues
# (1) tp-tb-memo1-x-city: TB1's frozen-frame bench at route 150 s, both switches paired loop by loop (VICTORY_AB), and
# a minute later (2) tp-rvcheck-x-city: the owner's route with VICTORY_ROOT_MEMO=check, the told and card checks and
# captures. Series X city only. Each waits its turn in its own process.
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$out = "$tools\tprof-safe-build-3.out"
while (-not (Select-String -Path $out -Pattern 'finished .* exit code' -Quiet -ErrorAction SilentlyContinue)) { Start-Sleep 30 }
if (-not (Select-String -Path $out -Pattern 'exit code 0' -Quiet) -or -not (Test-Path 'E:\crash\victory-scarlett-5080-runs\tprof-3\victory.exe')) {
    Write-Host 'queue-memo: build 3 failed; nothing queued'; exit 3
}
$bench = 'VICTORY_TBENCH=150;VICTORY_AB=10,VICTORY_ROOT_MEMO,VICTORY_REMOVED_EVERY;VICTORY_ROOT_MEMO=1;VICTORY_REMOVED_EVERY=32;VICTORY_TPROF=1;VICTORY_TPROF_CENSUS=0'
$check = 'VICTORY_ROOT_MEMO=check;VICTORY_REMOVED_EVERY=32;VICTORY_TPROF=1;VICTORY_TPROF_CENSUS=0;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_CAPTURE=captures-tp-rvcheck-x-city'
Write-Host ("queue-memo: {0:HH:mm:ss} queueing tp-tb-memo1-x-city" -f (Get-Date))
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$tools\route-run.ps1", 'tp-tb-memo1-x-city', '-Build', 'tprof-3', '-Seconds', '300', '-Extra', ('"' + $bench + '"')) -RedirectStandardOutput "$tools\tp\run-tp-tb-memo1.out"
Start-Sleep 60
Write-Host ("queue-memo: {0:HH:mm:ss} queueing tp-rvcheck-x-city" -f (Get-Date))
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$tools\route-run.ps1", 'tp-rvcheck-x-city', '-Build', 'tprof-3', '-Seconds', '600', '-Extra', ('"' + $check + '"')) -RedirectStandardOutput "$tools\tp\run-tp-rvcheck.out"
