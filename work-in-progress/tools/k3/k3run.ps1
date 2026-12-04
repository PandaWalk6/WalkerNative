# K3 run helper: baseline switches (+ Series X switches) + extra + captures, then run.ps1 (waits in the queue).
# powershell -File k3run.ps1 -Label pl-x -Seconds 420 -Extra "A=1;B=2" -From 2000 -To 6000 -Step 50 -Build planes-8 -Saves bench-saves-mandy -Console series-x
param([string]$Label, [int]$Seconds = 420, [string]$Extra = '', [int]$From = 4000, [int]$To = 6900, [int]$Step = 10,
      [string]$Build = 'planes-8', [string]$Saves = 'bench-saves', [string]$Console = 'series-s', [string]$Window = '960x540', [string]$Frames = '', [string]$Who = 'PICTURE FIXES - engineer K3')
$env:NO_COLOR = '1'
$base = 'VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1'
if ($Console -eq 'series-x') { $base += ';VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048' }
$frames = (($From..$To) | Where-Object { ($_ - $From) % $Step -eq 0 }) -join ','
if ($Frames) { $frames = $Frames }
$set = $base
if ($Extra) { $set += ';' + $Extra }
$set += ";VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-$Label;VICTORY_CAPTURE_FRAMES=$frames"
Write-Host "K3RUN $Label build=$Build saves=$Saves console=$Console extra=$Extra frames=$From..$To/$Step"
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 $Label $Seconds "$set" -Build $Build -Saves $Saves -ConsoleProfile $Console -Window $Window -Who $Who
