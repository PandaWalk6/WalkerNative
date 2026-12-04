# wait-results.ps1 (engineer TP1): one quiet wait until each named run has a result.json newer than -Since and its
# game has gone, or until -Hours pass. Prints one line per run at the end. Reads only.
param([string[]]$Labels, [datetime]$Since, [double]$Hours = 4)
$runs = 'E:\crash\victory-scarlett-5080-runs'
$until = (Get-Date).AddHours($Hours)
function Test-Done([string]$l) {
    $r = Join-Path $runs "bench-$l\result.json"
    (Test-Path $r) -and ((Get-Item $r).LastWriteTime -gt $Since)
}
while ((Get-Date) -lt $until) {
    $left = @($Labels | Where-Object { -not (Test-Done $_) })
    if ($left.Count -eq 0) { break }
    Start-Sleep 30
}
Start-Sleep 20
foreach ($l in $Labels) { '{0}: {1}' -f $l, $(if (Test-Done $l) { 'result.json ' + (Get-Item (Join-Path $runs "bench-$l\result.json")).LastWriteTime } else { 'NOT DONE' }) }
Get-Date
