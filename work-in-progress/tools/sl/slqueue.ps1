# (Engineer S1) Waits for a moment safe.ps1 itself would call safe, with the timing-test check done right, then hands
# the job to safe-build.ps1 (which takes the lock only while the job runs).
# Why: safe-build.ps1 finds the test's run.ps1 by a pattern that also matches a wrapper named "...run.ps1" (engineer U1's
# uprun.ps1, whose command line has no VICTORY_AB=); it then took the timing test up-census-s-city for a plain test and
# started jobs beside it (2026-12-01 21:38-21:40). This guard accepts only run.ps1 itself (preceded by \ / space or ").
#   powershell -File slqueue.ps1 -Job "<PowerShell command for safe-build -Shell powershell>" -Who "<who>" [-Need 240]
# -Need: seconds the job needs; beside a plain test it starts only if that test has been in the game less than
# (its length - Need) ... approximated as: less than 180 s, as safe-build's own rule.
param([Parameter(Mandatory)][string]$Job, [string]$Who = 'engineer S1', [string]$Log = '')
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$quiet = @(Get-Content (Join-Path $tools 'quiet-labels.txt') | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
$said = Get-Date '2000-01-01'
while ($true) {
    $ps = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe' OR Name='pwsh.exe'" -ErrorAction SilentlyContinue)
    $play = $ps | Where-Object { $_.CommandLine -match 'play-3070\.ps1' -and $_.CommandLine -match '(?i)\s-Bench\s+\S+' } | Select-Object -First 1
    $runs = @($ps | Where-Object { $c = [string]$_.CommandLine; $c -match '(^|[\\/\s"''])run\.ps1["'']?\s+["'']?[^\s"'']+' -and $c -notmatch '[;&\$\{\|].*run\.ps1' })
    $ok = $false
    if ($play) {
        $label = if ($play.CommandLine -match '(?i)\s-Bench\s+["'']?([^\s"'']+)') { $Matches[1] } else { '?' }
        $mine = $runs | Where-Object { $_.CommandLine -match ('(^|[\\/\s"''])run\.ps1["'']?\s+["'']?' + [regex]::Escape($label) + '(\s|"|''|$)') } | Select-Object -First 1
        $timing = if ($mine) { [string]$mine.CommandLine -match 'VICTORY_AB=' } else { $true }
        foreach ($q in $quiet) { if ($label.StartsWith($q)) { $timing = $true } }
        $age = ((Get-Date) - $play.CreationDate).TotalSeconds
        $ok = (-not $timing) -and $age -lt 180
        $why = "'$label' in the game (timing or quiet: $timing, $([int]$age) s)"
    } else {
        $ok = $runs.Count -eq 0
        $why = "no game; $($runs.Count) tests waiting"
    }
    if ($ok) { break }
    if (((Get-Date) - $said).TotalSeconds -ge 300) { Write-Host ("{0:HH:mm:ss} slqueue: waiting ({1})" -f (Get-Date), $why); $said = Get-Date }
    Start-Sleep 5
}
Write-Host ("{0:HH:mm:ss} slqueue: handing the job to safe-build" -f (Get-Date))
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $tools 'safe-build.ps1') -Shell powershell -Who $Who $Job
exit $LASTEXITCODE
