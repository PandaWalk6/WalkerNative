# tn\r6.ps1 (engineer TN1): run 6 (asked by the lead 03:10): TB1's frozen-frame bench on tnative-5 with the table
# knockout (VICTORY_KO_TABLES: in the bench's loops a bind does no table work at all) and native binding, both
# switched loop by loop; the mirror census with the fresh-table slots by kind and memory class during the route.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;VICTORY_MIRROR_CENSUS=1;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_TBENCH=150;' +
         'VICTORY_AB=10,VICTORY_KO_TABLES,VICTORY_BIND_NATIVE'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-ko1-x-city -Build tnative-5 -Extra $extra -Seconds 300 *> "$tn\r6.out"
