# tn\r5.ps1 (engineer TN1, run 5, approved by the lead 03:0x): plain =0 on tnative-3 (VICTORY_BIND_NATIVE unset, no
# VICTORY_AB), told + card checks as in tn-pic1 (so the frame pace and frame numbers match it: its black ground at frames
# 7774 / 8518 = route 398 / 428 s), captures every 125 frames over 6500-9500 and every 250 over 4000-6000, with the
# frames' draw listings (VICTORY_OPS_BY_RECORDING). Is the black shaded ground of tn-pic1's =0 side in a plain =0 run?
$tn = $PSScriptRoot
$extra = 'VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_OPS_BY_RECORDING=1;' +
         'VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-tn-eq0-x-city;VICTORY_CAPTURE_FRAMES=4000,4250,4500,4750,5000,5250,5500,5750,6000,6500,6625,6750,6875,7000,7125,7250,7375,7500,7625,7750,7875,8000,8125,8250,8375,8500,8625,8750,8875,9000,9125,9250,9375,9500;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-eq0-x-city -Build tnative-3 -Extra $extra -Seconds 600 *> "$tn\r5.out"
