# (Engineer Q1) queue q-sched-s-city through run.ps1 (settings from q1\settings-q-sched-s-city.txt).
$set = (Get-Content 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\q1\settings-q-sched-s-city.txt' -Raw).Trim()
& powershell -NoProfile -ExecutionPolicy Bypass -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1' q-sched-s-city 600 $set -Build line-2 -Saves bench-saves-city -ConsoleProfile series-s
exit $LASTEXITCODE
