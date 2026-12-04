# tn\r2.ps1 (engineer TN1): run 2, on tnative-1: native binding =1 + notes + CBV_COMPUTED=root, the WHOLE switch
# VICTORY_BIND_NATIVE switched every 10 s (VICTORY_AB=10,VICTORY_BIND_NATIVE: each list binds the =1 or the =0 form of
# its pipelines), the told and card checks on, the list meters (VICTORY_LIST_CALLS: the tables split by part), crit meter, captures around every 3rd change of phase
# (VICTORY_CAPTURE_AB=3; the base list of capture frames cleared), TN1's own cache folder. The picture and checks run,
# and the warm-up of tnative-1's translations (its translator source hash is new). Queues through route-run.ps1.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;' +
         'VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_LIST_CALLS=1;' +
         'VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-tn-pic1-x-city;VICTORY_CAPTURE_AB=3;VICTORY_CAPTURE_FRAMES=0;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_AB=10,VICTORY_BIND_NATIVE'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-pic1-x-city -Build tnative-3 -Extra $extra -Seconds 600 *> "$tn\r2.out"
