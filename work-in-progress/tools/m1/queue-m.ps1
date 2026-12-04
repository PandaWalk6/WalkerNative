# (Engineer M1) one city run on all-1 with runcpu.py beside it: powershell -File queue-m.ps1 <label> [<after-label>]
# Settings from m1\settings-<label>.txt (bench-all-pic-on-s-city's set without the picture captures). Queued only
# once <after-label> (Q1's second arm) has started, so this run does not land between the two arms of Q1's pair.
param([string]$Label, [string]$After = '')
$runs = 'E:\crash\victory-scarlett-5080-runs'
if ($After) {
    while (-not (Test-Path "$runs\bench-$After\game.pid")) {
        $waiting = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -match "run\.ps1.*\b$([regex]::Escape($After))\b" })
        if ($waiting.Count -eq 0 -and -not (Test-Path "$runs\bench-$After")) { break }   # that arm is gone: no wait
        Start-Sleep 15
    }
}
$set = (Get-Content "$runs\fault-sites\tools\m1\settings-$Label.txt" -Raw).Trim()
$py = (Get-Command python).Source
Start-Process -FilePath $py -ArgumentList @('-I', "$runs\fault-sites\tools\m1\runcpu.py", $Label, '--max-s', '780') -WindowStyle Hidden `
    -RedirectStandardOutput "$runs\fault-sites\tools\m1\runcpu-$Label.out" -RedirectStandardError "$runs\fault-sites\tools\m1\runcpu-$Label.err"
& powershell -NoProfile -ExecutionPolicy Bypass -File "$runs\fault-sites\tools\run.ps1" $Label 600 $set -Build all-1 -Saves bench-saves-city -ConsoleProfile series-s -Who 'MACHINE SATURATION CENSUS - engineer M1'
exit $LASTEXITCODE
