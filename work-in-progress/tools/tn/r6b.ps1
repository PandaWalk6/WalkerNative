# tn\r6b.ps1 (engineer TN1): run 6 as r6.ps1 (tn-ko1: TB1's frozen-frame bench, the table knockout VICTORY_KO_TABLES and
# native binding switched loop by loop, the mirror census with the fresh-table slots by kind and memory class), on
# tnative-6 instead of tnative-5: the same translator (warm cache) plus the timers of a table's time by kind of work
# (TPROF "inside:" rows: D3D12 descriptor calls, host copies found, slot holds). Requeued 04:2x.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;VICTORY_MIRROR_CENSUS=1;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_TBENCH=150;' +
         'VICTORY_AB=10,VICTORY_KO_TABLES,VICTORY_BIND_NATIVE'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-ko1-x-city -Build tnative-6 -Extra $extra -Seconds 300 *> "$tn\r6b.out"
