# tn\r8.ps1 (engineer TN1, run 8, asked by the lead 03:5x in place of tn-eq1): tn-pic2 on tnative-5: the whole switch
# VICTORY_BIND_NATIVE switched every 10 s (VICTORY_AB=10,VICTORY_BIND_NATIVE), a capture pair at EVERY change of phase
# (VICTORY_CAPTURE_AB=1: the frame before the change and the change + 4) with each capture's draw listing
# (VICTORY_CAPTURE_AB_LIST=1, whole lists by recording frame: VICTORY_OPS_BY_RECORDING=1), told + card checks, crit meter,
# the base list of capture frames cleared. Counts same-view pairs black on one side only, ~60 captures at =1.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;' +
         'VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_OPS_BY_RECORDING=1;' +
         'VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-tn-pic2-x-city;VICTORY_CAPTURE_AB=1;VICTORY_CAPTURE_AB_LIST=1;VICTORY_CAPTURE_FRAMES=0;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;VICTORY_AB=10,VICTORY_BIND_NATIVE'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-pic2-x-city -Build tnative-5 -Extra $extra -Seconds 600 *> "$tn\r8.out"
