# Runs a build or a heavy analysis job at a moment when it cannot spoil a timing test.
#   powershell -File safe-build.ps1 "<command line for Git Bash>"      e.g. "cd /e/crash/... && cargo +1.98.1 build ..."
#   powershell -File safe-build.ps1 -Shell powershell "<PowerShell command line>"
# It WAITS until one of these is true, then runs the command and returns its exit code:
#   - a test is in the game, it is NOT a timing test (its settings have no VICTORY_AB=), and it started less than
#     $FreshSeconds ago (so the job is done before that test ends), or
#   - no test is in the game and none is waiting.
# While the job runs it keeps a lock file in tools\build-locks\; run.ps1 will not start a timing test while a fresh
# lock exists. So: timing tests and builds never overlap, and nobody has to hold the game slot for a build.
# It never touches the game slot's mutex and never stops anyone's process.
param([Parameter(Mandatory, Position = 0)][string]$Command, [string]$Shell = 'bash', [int]$FreshSeconds = 180, [string]$Who = '', [switch]$SelfTest, [string]$BesideLabel = '')
# -BesideLabel <label>: this job IS the one defined load of the test with exactly that label (a "-load" run). It
# starts as soon as that test is in the game, whether the test is a timing test, on the quiet list or past its first
# seconds, and it starts beside no other test. Only for the load a test was designed to run with (lead, 2026-12-01).
# -SelfTest: the lead's check of this script only: it does not wait for a safe moment. Never use it for real work.
$locks = Join-Path $PSScriptRoot 'build-locks'
New-Item -ItemType Directory -Force $locks | Out-Null
# A waiting job leaves <pid>.wait here (lead, 2026-12-04): once it is 20 minutes old, run.ps1 holds the next timing
# or quiet test back for up to a minute so this job finds a gap (the gaps between tests are shorter than the 5-s
# poll below, so without it a job could wait for hours). Not for -BesideLabel jobs, which wait for one named test.
$waitMark = Join-Path $locks ("$PID.wait")
if (-not $SelfTest -and -not $BesideLabel) { Set-Content -Path $waitMark -Value ("{0:HH:mm:ss} {1} {2}" -f (Get-Date), $Who, $Command) -Encoding ascii }
$said = Get-Date '2000-01-01'
while (-not $SelfTest) {
    $ps = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe' OR Name='pwsh.exe'" -ErrorAction SilentlyContinue)
    $play = $ps | Where-Object { $_.CommandLine -match 'play-3070\.ps1' -and $_.CommandLine -match '(?i)\s-Bench\s+\S+' } | Select-Object -First 1
    $waiting = @($ps | Where-Object { $c = [string]$_.CommandLine; $i = $c.IndexOf('run.ps1'); $i -gt 0 -and $c.Substring(0, $i) -notmatch '[;&\$\{\|]' -and $c.Substring($i + 7) -match '^["'']?\s+["'']?[^\s"'']+' }).Count
    $why = ''
    if ($play) {
        $label = if ($play.CommandLine -match '(?i)\s-Bench\s+["'']?([^\s"'']+)') { $Matches[1] } else { '?' }
        if ($BesideLabel) {
            if ($label -eq $BesideLabel) { break }
            if (((Get-Date) - $said).TotalSeconds -ge 60) { Write-Host "safe-build: waiting (the load for '$BesideLabel' starts only beside that test; '$label' is in the game)."; $said = Get-Date }
            Start-Sleep 5; continue
        }
        $run = $ps | Where-Object { $_.CommandLine -match ('run\.ps1["'']?\s+["'']?' + [regex]::Escape($label) + '(\s|"|''|$)') } | Select-Object -First 1
        $timing = if ($run) { [string]$run.CommandLine -match 'VICTORY_AB=' } else { [string]$play.CommandLine -match 'VICTORY_AB=' }
        # A test started through a wrapper script (its settings come from a file, so no command line shows them) is
        # read from what the game was really given: the test folder's env.txt (lead, 2026-12-01, after S1's report:
        # up-census-s-city was taken for a plain test and three jobs started beside it).
        if (-not $timing) {
            $envFile = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) "bench-$label\env.txt"
            if (-not (Test-Path $envFile)) { $why = "'$label' is starting (its settings are not written yet)"; if (((Get-Date) - $said).TotalSeconds -ge 60) { Write-Host "safe-build: waiting ($why)."; $said = Get-Date }; Start-Sleep 5; continue }
            if (Select-String -Path $envFile -Pattern '^VICTORY_AB=' -Quiet) { $timing = $true }
        }
        # A run with the told or card check on is a correctness run, never a timing test (the checks cost 15-20 ms a
        # frame), whatever else its settings say: a build may run beside it at any point of the run, unless its label
        # is on the quiet list (lead, 2026-12-02: two builds had waited 4 hours behind check runs that carried a no-op
        # VICTORY_AB only to look like timing tests).
        $checkRun = $false
        $envFile2 = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) "bench-$label\env.txt"
        if ((Test-Path $envFile2) -and (Select-String -Path $envFile2 -Pattern '^VICTORY_(CARD|TOLD)_CHECK=1' -Quiet)) {
            $onQuiet = $false; $quietF = Join-Path $PSScriptRoot 'quiet-labels.txt'
            if (Test-Path $quietF) { foreach ($q in @(Get-Content $quietF | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })) { if ($label.StartsWith($q)) { $onQuiet = $true } } }
            if (-not $onQuiet) { $checkRun = $true; $timing = $false }
        }
        # Tests the lead wants undisturbed although they are not timing tests: label prefixes in quiet-labels.txt.
        if (-not $timing) {
            $quiet = Join-Path $PSScriptRoot 'quiet-labels.txt'
            if (Test-Path $quiet) { foreach ($q in @(Get-Content $quiet | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })) { if ($label.StartsWith($q)) { $timing = $true } } }
        }
        $age = ((Get-Date) - $play.CreationDate).TotalSeconds
        if ($timing) { $why = "the timing or quiet test '$label' is in the game" }
        elseif ($checkRun) { break }
        elseif ($age -gt $FreshSeconds) { $why = "'$label' has been in the game $([int]$age) s: too late to finish beside it" }
        else { break }
    } elseif ($BesideLabel) { $why = "the load for '$BesideLabel' waits for that test to be in the game" }
    elseif ($waiting -le 0) { break }
    # Starvation rule (lead, 2026-12-04): when every waiting test is a timing or quiet test, a job never finds a test
    # to run beside (seven builds waited 45 minutes). A job that has waited 20 minutes starts in the gap between two
    # tests; its lock makes the next timing or quiet test wait for it (run.ps1).
    elseif (((Get-Date) - (Get-Process -Id $PID).StartTime).TotalSeconds -ge 1200) { Write-Host 'safe-build: starting between two tests after waiting 20 minutes.'; break }
    # A build window is already open (another job holds a live lock and no test is in the game): join it, so all the
    # waiting jobs drain in one window instead of each opening its own (lead, 2026-12-04).
    # Only while the window is young (its oldest live lock under 10 minutes old): otherwise one build after another
    # joins and the tests never get the slot back (03:03-03:15 on 2026-12-04: tn-eq0 held the slot behind two builds).
    elseif (@(Get-ChildItem $locks -Filter '*.lock' -ErrorAction SilentlyContinue | Where-Object { $_.BaseName -match '^\d+$' -and [int]$_.BaseName -ne $PID -and (Get-Process -Id ([int]$_.BaseName) -ErrorAction SilentlyContinue) -and ((Get-Date) - $_.CreationTime).TotalSeconds -lt 600 }).Count -gt 0) { Write-Host 'safe-build: joining the open build window.'; break }
    else { $why = 'between two tests' }
    if (((Get-Date) - $said).TotalSeconds -ge 60) { Write-Host "safe-build: waiting ($why)."; $said = Get-Date }
    Start-Sleep 5
}
# Memory guard (lead, 2026-12-01 23:00, after the PC's reset and a 12 GB trace walk beside a 29 GB game brought the
# machine's committed memory to 69.6 of 80.9 GB): no heavy job starts while more than 75 % of the commit limit is in
# use. It waits at most 30 minutes, then starts anyway and says so.
$memSince = Get-Date
while (-not $SelfTest) {
    $m = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction SilentlyContinue
    if (-not $m -or [double]$m.CommitLimit -le 0 -or ([double]$m.CommittedBytes / [double]$m.CommitLimit) -le 0.75) { break }
    if (((Get-Date) - $memSince).TotalMinutes -ge 30) { Write-Host 'safe-build: committed memory is still over 75 % of the limit after 30 minutes; starting anyway.'; break }
    if (((Get-Date) - $said).TotalSeconds -ge 60) { Write-Host ("safe-build: waiting (committed memory {0:N1} of {1:N1} GB: over 75 %; another heavy job or a trace walk is running)." -f ($m.CommittedBytes / 1GB), ($m.CommitLimit / 1GB)); $said = Get-Date }
    Start-Sleep 10
}
$lock = Join-Path $locks ("$PID.lock")
Set-Content -Path $lock -Value ("{0:HH:mm:ss} {1} {2}" -f (Get-Date), $Who, $Command) -Encoding ascii
Remove-Item $waitMark -Force -ErrorAction SilentlyContinue
Write-Host "safe-build: started $(Get-Date -Format HH:mm:ss)."
# The job runs as a child process while THIS script keeps the lock's time fresh every 10 s (run.ps1 treats a lock as
# live while its file is younger than 3 minutes or while the process that owns it, named in the file name, is alive).
$code = 1; $script = $null
try {
    # The command goes into a script file, so no quote, pipe or redirection in it is lost on the way.
    $ext = if ($Shell -eq 'powershell') { 'ps1' } else { 'sh' }
    $script = Join-Path $locks ("$PID.job.$ext")
    [IO.File]::WriteAllText($script, ($Command + "`n"), (New-Object Text.UTF8Encoding($false)))
    if ($Shell -eq 'powershell') { $child = Start-Process powershell -NoNewWindow -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + $script + '"')) }
    else { $child = Start-Process 'C:\Program Files\Git\bin\bash.exe' -NoNewWindow -PassThru -ArgumentList @('-l', ('"' + $script.Replace([char]92, [char]47) + '"')) }
    [void]$child.Handle
    while (-not $child.HasExited) { try { (Get-Item $lock).LastWriteTime = Get-Date } catch { }; Start-Sleep 10 }
    $code = $child.ExitCode
} finally {
    Remove-Item $lock -Force -ErrorAction SilentlyContinue
    if ($script) { Remove-Item $script -Force -ErrorAction SilentlyContinue }
}
Write-Host "safe-build: finished $(Get-Date -Format HH:mm:ss), exit code $code."
exit $code
