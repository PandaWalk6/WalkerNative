# (Engineer CC) Replaces one of MY waiting runs (same label, so the lead's next= line still names it) with a new command:
#   powershell -File requeue.ps1 <label> <seconds> <build> <saves> <profile> "<extra>"
# Stops only the waiting run.ps1 process(es) of that label whose -Who is engineer CC's, and only if the game is not
# running that label; then queues it again through q.ps1.
param([string]$Label, [int]$Seconds, [string]$Build, [string]$Saves, [string]$ConsoleProfile, [string]$Extra = '')
if (Test-Path "E:\crash\victory-scarlett-5080-runs\bench-$Label") { "NOT replaced: $Label has started"; exit 1 }
$mine = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -match [regex]::Escape("run.ps1 $Label ") -and $_.CommandLine -match 'engineer CC' })
$outer = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -match [regex]::Escape("run.ps1 $Label ") -and $_.CommandLine -match 'NO_COLOR' })
foreach ($p in $mine + $outer) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue; "stopped $($p.ProcessId)" }
& powershell -NoProfile -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\cc\q.ps1 $Label $Seconds $Build $Saves $ConsoleProfile $Extra
