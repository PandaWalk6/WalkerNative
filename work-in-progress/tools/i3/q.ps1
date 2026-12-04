# (Engineer I3, copied from I2's) powershell -File q.ps1 <label> <seconds> <kind> <saves> <profile> <build> [<extra switches>]
# kind: S-base | S-full | X-base | X-full (the brief's switch strings); extra is appended (';'-separated).
# Starts one detached run.ps1 waiter (it takes the bench mutex and its turn itself). Skips labels already done or waiting.
param([string]$Label, [int]$Sec, [string]$Kind, [string]$SaveSet, [string]$Prof, [string]$Bld, [string]$Extra = '')
$env:NO_COLOR = '1'
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$tool = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1'
$B = 'VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1'
$XT = 'VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048'
$IP = 'VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1'
$set = switch ($Kind) { 'S-base' { $B } 'S-full' { "$B;$IP" } 'X-base' { "$B;$XT" } 'X-full' { "$B;$XT;$IP" } default { throw "kind $Kind" } }
if ($Extra) { $set = "$set;$Extra" }
if (Test-Path "E:\crash\victory-scarlett-5080-runs\bench-$Label\result.json") { Write-Host "done already: $Label"; exit 0 }
$waiting = (Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -match 'run\.ps1' } | ForEach-Object { $_.CommandLine }) -join "`n"
if ($waiting -match [regex]::Escape("run.ps1 $Label ")) { Write-Host "already waiting: $Label"; exit 0 }
$argline = "-NoProfile -File $tool $Label $Sec `"$set`" -Build $Bld -Saves $SaveSet -ConsoleProfile $Prof -Who `"INTEGRATION - engineer I3`""
$p = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList $argline -RedirectStandardOutput "$dir\out-$Label.txt" -RedirectStandardError "$dir\err-$Label.txt"
Add-Content "$dir\launch.log" "$(Get-Date -Format HH:mm:ss) waiting $Label pid $($p.Id) | $Sec s | $SaveSet | $Prof | $Bld | $set"
Write-Host "waiting: $Label pid $($p.Id)"
Start-Sleep 4

