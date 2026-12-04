# (Engineer Q1) queue one run: powershell -File queue-one.ps1 <label> <build> <saves> (settings from q1\settings-<label>.txt)
param([string]$Label, [string]$Build, [string]$Saves)
$set = (Get-Content "E:\crash\victory-scarlett-5080-runs\fault-sites\tools\q1\settings-$Label.txt" -Raw).Trim()
& powershell -NoProfile -ExecutionPolicy Bypass -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1' $Label 600 $set -Build $Build -Saves $Saves -ConsoleProfile series-s
exit $LASTEXITCODE
