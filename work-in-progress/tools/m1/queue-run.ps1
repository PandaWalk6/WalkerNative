# (Engineer M1) one run through run.ps1: powershell -File queue-run.ps1 <label> [-Build tiers-1] [-Sampler] [-Machine]
# Settings from m1\settings-<label>.txt. -Sampler: runcpu.py beside it; -Machine: th\machine.ps1 beside it (other
# processes' load, for the pair rule). Both wait for the run's game.pid.
param([string]$Label, [string]$Build = 'tiers-1', [switch]$Sampler, [switch]$Machine, [int]$Seconds = 600)
$runs = 'E:\crash\victory-scarlett-5080-runs'
$t = "$runs\fault-sites\tools"
$set = (Get-Content "$t\m1\settings-$Label.txt" -Raw).Trim()
if ($Sampler) {
    $py = (Get-Command python).Source
    Start-Process -FilePath $py -ArgumentList @('-I', "$t\m1\runcpu.py", $Label, '--max-s', '780') -WindowStyle Hidden `
        -RedirectStandardOutput "$t\m1\runcpu-$Label.out" -RedirectStandardError "$t\m1\runcpu-$Label.err"
}
if ($Machine) { Start-Process powershell -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $t\th\machine.ps1 -Label $Label" | Out-Null }
& powershell -NoProfile -ExecutionPolicy Bypass -File "$t\run.ps1" $Label $Seconds $set -Build $Build -Saves bench-saves-city -ConsoleProfile series-s -Who 'TIERS (VICTORY_THIN_TIERS) - engineer M1'
exit $LASTEXITCODE
