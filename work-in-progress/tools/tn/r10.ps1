# tn\r10.ps1 (engineer TN1, run 10, asked by the lead 2026-12-04): tn-rec1-x-city on tstride-1: ONE short run of the
# Series X city route at stock settings (the series-x profile's 4K output) that records one frame with the replay's
# recorder (VICTORY_RECORD, at present 4500: route ~150 s, the street TB1's bench froze, ~63k list calls, meshlet
# culling and heavy draws). VICTORY_STRIDES_ON_CARD unset: the stride tables lie as in every build (upload memory);
# the replay moves them (--buffers vram --only-buffers "name=element strides"). Read with tn\replay-strides.sh.
$tn = $PSScriptRoot
$extra = 'VICTORY_RECORD=E:\crash\victory-scarlett-5080-runs\rec-tn-rec1;VICTORY_RECORD_AT=f4500;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache'
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" tn-rec1-x-city -Build tstride-1 -Extra $extra -Seconds 300 *> "$tn\r10.out"
