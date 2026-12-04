# go.ps1 <label> <seconds> <set file> <saves> [-Console series-s] [-Build all-1] [-Machine]: one run through run.ps1
# with the settings of a .set file; -Machine starts th\machine.ps1 beside it (it waits for the run's game.pid). (I5)
param([string]$Label, [int]$Seconds, [string]$SetFile, [string]$Saves, [string]$Console = 'series-s', [string]$Build = 'all-1', [switch]$Machine, [string]$Who = 'ALL ON TOGETHER - engineer I5')
$t = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
if (Test-Path (Join-Path "$t\i5" "skip-$Label")) { Write-Host "go.ps1: $Label skipped (skip file)"; exit 9 }
$set = (Get-Content -Raw (Join-Path "$t\i5" $SetFile)).Trim()
if ($Machine) { Start-Process powershell -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $t\th\machine.ps1 -Label $Label" | Out-Null }
& powershell -NoProfile -ExecutionPolicy Bypass -File "$t\run.ps1" $Label $Seconds $set -Saves $Saves -ConsoleProfile $Console -Build $Build -Who $Who
exit $LASTEXITCODE
