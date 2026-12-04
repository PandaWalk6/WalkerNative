# (Engineer I2) powershell -File requeue.ps1 <label> [<label> ...] : relaunches, in the order given, the verbatim run.ps1
# lines of queued-at-reboot.txt (Who set to engineer I2), as detached waiters 4 s apart. Skips done or waiting labels.
$env:NO_COLOR = '1'
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$lines = @{}
foreach ($ln in Get-Content "$dir\queued-at-reboot.txt") { if ($ln -match 'run\.ps1 (\S+) ') { $lines[$Matches[1]] = $ln } }
$waiting = (Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -match 'run\.ps1' } | ForEach-Object { $_.CommandLine }) -join "`n"
foreach ($lab in $args) {
    if (-not $lines.ContainsKey($lab)) { Write-Host "no line for $lab"; continue }
    if (Test-Path "E:\crash\victory-scarlett-5080-runs\bench-$lab\result.json") { Write-Host "done already: $lab"; continue }
    if ($waiting -match [regex]::Escape("run.ps1 $lab ")) { Write-Host "already waiting: $lab"; continue }
    $argline = '-NoProfile ' + ($lines[$lab] -replace '^powershell\s+', '') -replace '-Who "[^"]*"', '-Who "INTEGRATION - engineer I2"'
    $p = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList $argline -RedirectStandardOutput "$dir\out-$lab.txt" -RedirectStandardError "$dir\err-$lab.txt"
    Add-Content "$dir\launch.log" "$(Get-Date -Format HH:mm:ss) requeued $lab pid $($p.Id)"
    Write-Host "waiting: $lab pid $($p.Id)"
    Start-Sleep 4
}
