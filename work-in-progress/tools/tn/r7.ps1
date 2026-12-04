# tn\r7.ps1 (engineer TN1, run 7, asked by the lead 03:27 in place of tn-ab1): plain =1 on tnative-3 (BIND_NATIVE=1,
# BIND_MOVED=notes, BIND_CBV_COMPUTED=root, no A/B), told + card checks, captures every 125 frames over the whole route
# with their draw listings (VICTORY_OPS_BY_RECORDING): the first step of making =1 the default, and ~80 captures at =1
# for the count of black blocks.
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_OPS_BY_RECORDING=1;' +
         'VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-tn-eq1-x-city;VICTORY_CAPTURE_FRAMES=2500,2625,2750,2875,3000,3125,3250,3375,3500,3625,3750,3875,4000,4125,4250,4375,4500,4625,4750,4875,5000,5125,5250,5375,5500,5625,5750,5875,6000,6125,6250,6375,6500,6625,6750,6875,7000,7125,7250,7375,7500,7625,7750,7875,8000,8125,8250,8375,8500,8625,8750,8875,9000,9125,9250,9375,9500,9625,9750,9875,10000,10125,10250,10375,10500,10625,10750,10875,11000,11125,11250,11375,11500,11625,11750,11875,12000,12125,12250,12375,12500;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-eq1-x-city -Build tnative-3 -Extra $extra -Seconds 600 *> "$tn\r7.out"
