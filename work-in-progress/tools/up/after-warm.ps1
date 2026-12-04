# after-warm.ps1 <label> <seconds> <set file> <build> <saves> (engineer U1): the lead's rule of 2026-12-01 21:51 for
# timing runs: queue a run only when no `victory.exe ... warm` process (PB2's pipeline priming) exists. Waits (checks
# every 30 s) until none exists, then starts th\machine.ps1 beside the run (30 s samples, the other processes' load)
# and queues the run through uprun.ps1 (run.ps1). Reads only; writes the log line below and what run.ps1 writes.
param([string]$L, [int]$S, [string]$SetFile, [string]$B, [string]$Sv, [string]$P = 'series-s')
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$log = Join-Path $tools "up\after-warm-$L.log"
"{0:HH:mm:ss} waiting until no victory.exe warm process exists" -f (Get-Date) | Out-File $log -Encoding utf8
while (@(Get-CimInstance Win32_Process -Filter "Name='victory.exe'" -ErrorAction SilentlyContinue | Where-Object { [string]$_.CommandLine -match '\swarm(\s|$)' }).Count -gt 0) { Start-Sleep 30 }
"{0:HH:mm:ss} no warm process: sampler started, run queued" -f (Get-Date) | Out-File $log -Append -Encoding utf8
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $tools 'th\machine.ps1'), '-Label', $L, '-Every', '30') | Out-Null
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $tools 'up\uprun.ps1') $L $S $SetFile $B $Sv $P
"{0:HH:mm:ss} run.ps1 returned" -f (Get-Date) | Out-File $log -Append -Encoding utf8
