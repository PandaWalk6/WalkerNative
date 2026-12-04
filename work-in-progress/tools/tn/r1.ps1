# tn\r1.ps1 (engineer TN1): run 1, on chainscan-7 (no build of TN1's): native binding =1 + notes + CBV_COMPUTED=root,
# table sharing switched every 10 s (VICTORY_AB=10,VICTORY_BIND_SHARE), crit meter, TN1's own cache folder.
# Waits for tn\cache-ready.txt (the cache folder made through safe-build), then queues through route-run.ps1.
$tn = $PSScriptRoot
while (-not (Test-Path "$tn\cache-ready.txt")) { Start-Sleep 10 }
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_AB=10,VICTORY_BIND_SHARE'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-sh1-x-city -Build chainscan-7 -Extra $extra -Seconds 600 *> "$tn\r1.out"
