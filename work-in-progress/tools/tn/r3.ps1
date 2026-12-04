# tn\r3.ps1 (engineer TN1): run 3, the timing run: as run 2 without the checks and captures (tnative-N given as the
# first argument, default tnative-1; more VICTORY_AB switches as the second, e.g. ",VICTORY_X").
param([string]$Build = 'tnative-1', [string]$More = '', [string]$Label = 'tn-ab1-x-city', [string]$Also = '')
$tn = $PSScriptRoot
$extra = 'VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CRIT_METER=1;' +
         'VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\tnative-cache;' + $Also + 'VICTORY_AB=10,VICTORY_BIND_NATIVE' + $More
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tn\..\route-run.ps1" $Label -Build $Build -Extra $extra -Seconds 600 *> "$tn\$Label.out"
