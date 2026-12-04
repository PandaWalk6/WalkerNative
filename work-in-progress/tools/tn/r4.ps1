# tn\r4.ps1 (engineer TN1): run 4, TB1's frozen-frame bench on tnative-3 (tnative + tbench 75a2ea3 + the mirror
# census): the route to 150 s with the census and both switches changing every 10 s, then frame-at-150 s translated
# again loop by loop in each phase of VICTORY_BIND_NATIVE x VICTORY_BIND_DIRECT (TP1's part timers on every fourth
# round). 300 s. Queues through route-run.ps1.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;VICTORY_MIRROR_CENSUS=1;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_TBENCH=150;' +
         'VICTORY_AB=10,VICTORY_BIND_NATIVE,VICTORY_BIND_DIRECT'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-tb1-x-city -Build tnative-3 -Extra $extra -Seconds 300 *> "$tn\r4.out"
