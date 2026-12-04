# (Engineer Q1) queue one arm through run.ps1: powershell -File queue-pair.ps1 <label> (settings from q1\settings-<label>.txt)
param([string]$Label)
$set = (Get-Content "E:\crash\victory-scarlett-5080-runs\fault-sites\tools\q1\settings-$Label.txt" -Raw).Trim()
& powershell -NoProfile -ExecutionPolicy Bypass -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1' $Label 600 $set -Build line-2 -Saves bench-saves-city -ConsoleProfile series-s
exit $LASTEXITCODE
