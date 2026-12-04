# tn\r9.ps1 (engineer TN1, run 9, the lead's item 3 probe, 04:2x): TB1's frozen-frame bench on tnative-7 with
# VICTORY_BIND_NATIVE=2 (step 2c: placed buffer views as bounded table root SRVs) against =1 loop by loop
# (VICTORY_BIND_NATIVE_AB_OFF=1: the A/B's other form is =1), the table knockout crossed with it, table sharing on (its
# default), the fleck fix (BIND_MOVED=notes), the mirror census. New translator hash: a cold cache, so the bench freezes
# at route 240 s, after both forms of the start's pipelines are made.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=2;VICTORY_BIND_NATIVE_AB_OFF=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;VICTORY_MIRROR_CENSUS=1;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_TBENCH=240;' +
         'VICTORY_AB=10,VICTORY_BIND_NATIVE,VICTORY_KO_TABLES'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-p2a-x-city -Build tnative-7 -Extra $extra -Seconds 420 *> "$tn\r9.out"
