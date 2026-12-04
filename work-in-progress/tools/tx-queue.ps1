# Queues one tx-* run with the full S set (+ extra switches). Usage:
#   powershell -File q.ps1 <label> <seconds> <build> <prison|ow> <s|x> "<extra NAME=V;...>"
param([string]$Label, [int]$Seconds, [string]$Build, [string]$Save, [string]$Console, [string]$Extra = '')
$env:NO_COLOR = '1'
$s = 'VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1'
$cp = 'series-s'
if ($Console -eq 'x') {
    $cp = 'series-x'
    $s += ';VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048'
}
if ($Extra) { $s += ';' + $Extra }
$saves = if ($Save -eq 'prison') { 'bench-saves' } elseif ($Save -eq 'city') { 'bench-saves-city' } else { 'bench-saves-mandy' }
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 $Label $Seconds $s -Build $Build -Saves $saves -ConsoleProfile $cp -Who "TEXTURES TOLD - engineer T"
