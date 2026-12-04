# (Engineer W) Queues one city run detached: powershell -File q.ps1 <label> <seconds> <build> "<extra switches>"
# The combined S set (CC's $full: baseline + VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1) is always set; <extra> appended.
# Output: tools\w\out-<label>.txt.
param([string]$Label, [int]$Seconds, [string]$Build, [string]$Extra = '')
$full = 'VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1'
$set = if ($Extra) { "$full;$Extra" } else { $full }
$out = "E:\crash\victory-scarlett-5080-runs\fault-sites\tools\w\out-$Label.txt"
$args2 = "-NoProfile -ExecutionPolicy Bypass -Command `"`$env:NO_COLOR='1'; & powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 $Label $Seconds '$set' -Build $Build -Saves bench-saves-city -ConsoleProfile series-s -Who 'VALUE WAITS - engineer W' *> '$out'`""
$p = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList $args2
"queued $Label (pid $($p.Id)) at $(Get-Date -Format HH:mm:ss); output $out"
