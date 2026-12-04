# go.ps1 <label> <seconds> <set file> <saves> [-Console series-s] [-Build all2-1] [-Machine]: one run through run.ps1
# with the settings of a .set file in this folder; -Machine starts th\machine.ps1 beside it (it waits for the run's
# game.pid). Copy of ..\i5\go.ps1 for engineer I6.
param([string]$Label, [int]$Seconds, [string]$SetFile, [string]$Saves, [string]$Console = 'series-s', [string]$Build = 'all2-1', [switch]$Machine, [string]$Who = 'ALL ON + PARKED LANES - engineer I6')
$t = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$set = (Get-Content -Raw (Join-Path "$t\i6" $SetFile)).Trim()
if ($Machine) { Start-Process powershell -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $t\th\machine.ps1 -Label $Label" | Out-Null }
& powershell -NoProfile -ExecutionPolicy Bypass -File "$t\run.ps1" $Label $Seconds $set -Saves $Saves -ConsoleProfile $Console -Build $Build -Who $Who
exit $LASTEXITCODE
