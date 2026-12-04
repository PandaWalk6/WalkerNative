# powershell -File run.ps1 <label> <seconds> "<NAME=V;NAME=V>"   (waits for any running game, runs the replay bench)
# QUEUE ORDER (the owner's rules, 2026-11-30): ENGINEERS TAKE TURNS, one test each, so that one engineer with many
# tests waiting does not hold the others up. An engineer is the part of the label before the first '-' ('int', 'r2',
# 'tx', 'pl', ...). When the slot is free it goes to the engineer whose last test STARTED longest ago (never = first);
# among equals, engineers listed in queue-priority.txt (native work) go first, then whoever has waited longest. Within
# one engineer's tests: first queued, first run. queue-priority.txt can say "turns=native": then listed engineers take
# turns among themselves and the others run only while no listed test is waiting.
# MOVED UP BY THE LEAD (the owner's word, 2026-11-30: "as senior engineer your tests and any you decide can be moved up
# to next in q"): a test named on a "next=<label>" line of queue-priority.txt, and then any test whose label starts with
# a "first=<prefix>" prefix (the lead's own tests), takes the slot before the turns are looked at. A next= line is
# removed by its test when it starts.
# Tests already waiting when this script changes run it as it was when they started: requeue them to apply a change.
param([string]$Label, [int]$Seconds = 150, [string]$Set = '', [string]$Saves = 'bench-saves-mandy', [string]$Build = 'candidate-5080-ledger', [string]$ConsoleProfile = 'series-s', [string]$Window = '960x540', [string]$Who = 'PORT TEST - Fable - round 30 build (stage 1 + told at submit)')
# VICTORY_QUEUE_TEST=<log file>: a dry run that tests the queue itself (labels 'qtest-<engineer>-<n>', its own mutex,
# no game; its "bench" folders are made beside the log file).
$test = [string]$env:VICTORY_QUEUE_TEST
$reserved = Join-Path $PSScriptRoot 'slot-reserved.txt'
if ((Test-Path $reserved) -and -not $test) { $prefix = (Get-Content $reserved -TotalCount 1).Trim(); if ($prefix -and -not $Label.StartsWith($prefix)) { Write-Host "GAME SLOT RESERVED for runs labelled '$prefix*' (owner's instruction). '$Label' was NOT run. Do not retry until fault-sites\tools\slot-reserved.txt is gone."; exit 3 } }
$hold = Join-Path $PSScriptRoot 'hold-runs.txt'
if ((Test-Path $hold) -and -not $test -and -not $Label.StartsWith('pool-')) { Write-Host "HOLD: game runs are on hold (fault-sites\tools\hold-runs.txt). '$Label' waits until that file is gone."; while (Test-Path $hold) { Start-Sleep 20 } }

$benchRoot = if ($test) { Split-Path -Parent $test } else { 'E:\crash\victory-scarlett-5080-runs' }
$prioFile = if ($env:VICTORY_QUEUE_PRIORITY_FILE) { $env:VICTORY_QUEUE_PRIORITY_FILE } else { Join-Path $PSScriptRoot 'queue-priority.txt' }
function Get-QueueRules {
    $lines = @(); if (Test-Path $prioFile) { $lines = @(Get-Content $prioFile -ErrorAction SilentlyContinue | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') }) }
    $mode = 'all'; foreach ($x in $lines) { if ($x -match '^turns\s*=\s*(\w+)$') { $mode = $Matches[1].ToLower() } }
    $next = @(); $first = @()
    foreach ($x in $lines) { if ($x -match '^next\s*=\s*(\S+)$') { $next += $Matches[1] } elseif ($x -match '^first\s*=\s*(\S+)$') { $first += $Matches[1] } }
    [pscustomobject]@{ Mode = $mode; Prefixes = @($lines | Where-Object { -not $_.Contains('=') }); Next = $next; First = $first }
}
# The waiting test the lead moved up, if any: next= labels in the file's order, then first= prefixes, longest waiting first.
function Get-MovedUp($all, $rules) {
    foreach ($n in $rules.Next) { foreach ($w in $all) { if (($w.Label -replace '^qtest-', '') -eq $n) { return $w } } }
    $hit = @(); foreach ($w in $all) { if (Test-Listed $w.Label $rules.First) { $hit += $w } }
    if ($hit.Count) { return @($hit | Sort-Object Queued)[0] }
    return $null
}
function Get-Engineer([string]$l) { (($l -replace '^qtest-', '') -split '-')[0].ToLower() }
function Test-Listed([string]$l, $prefixes) { $bare = $l -replace '^qtest-', ''; foreach ($pf in $prefixes) { if ($bare.StartsWith($pf)) { return $true } }; return $false }
# When an engineer's last test started: the newest bench-<engineer>-* folder (made when a test starts).
function Get-LastServed([string]$g) {
    $pat = if ($test) { "bench-qtest-$g-*" } else { "bench-$g-*" }
    $t = [datetime]::MinValue
    foreach ($d in @(Get-ChildItem $benchRoot -Directory -Filter $pat -ErrorAction SilentlyContinue)) {
        if ($d.CreationTime -gt $t) { $t = $d.CreationTime }
        $e = Join-Path $d.FullName 'env.txt'; if (Test-Path $e) { $w = (Get-Item $e).LastWriteTime; if ($w -gt $t) { $t = $w } }
    }
    $t
}
# The OTHER tests waiting for the slot. While this test holds the mutex no other test is in the game, so every other
# run.ps1 process is a waiting one.
function Get-Waiting {
    $out = @()
    foreach ($p in @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe' OR Name='pwsh.exe'" -ErrorAction SilentlyContinue)) {
        if ($p.ProcessId -eq $PID) { continue }
        $cl = [string]$p.CommandLine
        $i = $cl.IndexOf('run.ps1', [StringComparison]::OrdinalIgnoreCase)
        if ($i -le 0 -or '\/ "'.IndexOf($cl[$i - 1]) -lt 0) { continue }          # run.ps1 itself, not xyz-run.ps1
        if ($cl.Substring(0, $i) -match '[;&\$\{\|]') { continue }                 # a script body that mentions run.ps1
        if ($cl.Substring($i + 7) -match '^["'']?\s+["'']?([^\s"'']+)') { $l = $Matches[1] } else { continue }
        if ($l.StartsWith('qtest-') -ne [bool]$test) { continue }                  # queue tests see only each other
        $out += [pscustomobject]@{ Label = $l; Engineer = (Get-Engineer $l); Queued = $p.CreationDate }
    }
    $out
}

$mutex = New-Object System.Threading.Mutex($false, $(if ($test) { 'victory-bench-lock-test' } else { 'victory-bench-lock' }))
$me = [pscustomobject]@{ Label = $Label; Engineer = (Get-Engineer $Label); Queued = (Get-Process -Id $PID).StartTime }
$nap = if ($test) { 1 } else { 5 }
$idleTurns = 0                      # times in a row this test found the slot free and stepped aside
while ($true) {
    $asked = Get-Date
    try { [void]$mutex.WaitOne() } catch [System.Threading.AbandonedMutexException] { }
    if (((Get-Date) - $asked).TotalSeconds -gt 3 * $nap) { $idleTurns = 0 }       # it had to wait: a test was running
    # A hold placed while this test waits: step aside until it is gone (lead, 2026-12-04: this line used to 'break',
    # which sent every waiting test straight into the game, out of turn, the moment a hold appeared).
    if ((Test-Path $hold) -and -not $test) { $mutex.ReleaseMutex(); Start-Sleep 20; continue }
    $rules = Get-QueueRules
    $all = @(Get-Waiting) + $me
    $moved = Get-MovedUp $all $rules
    if ($moved) {
        if ([object]::ReferenceEquals($moved, $me)) {
            $bare = $Label -replace '^qtest-', ''
            if ($rules.Next -contains $bare) { try { $keep = @(Get-Content $prioFile | Where-Object { ([string]$_).Trim() -notmatch ('^next\s*=\s*' + [regex]::Escape($bare) + '$') }); Set-Content -Path $prioFile -Value $keep -Encoding ascii } catch { } }
            break
        }
        if ($idleTurns * $nap -ge 240) { Write-Host "QUEUE: '$Label' takes the slot: it has been free for $($idleTurns * $nap) s and '$($moved.Label)', moved up by the lead, has not taken it."; break }
        if ($idleTurns -eq 0) { Write-Host "QUEUE: '$Label' steps aside: '$($moved.Label)' was moved up by the lead." }
        $mutex.ReleaseMutex(); $idleTurns++
        Start-Sleep $nap
        continue
    }
    $engs = @{}
    foreach ($w in $all) {
        if (-not $engs.ContainsKey($w.Engineer)) { $engs[$w.Engineer] = [pscustomobject]@{ Engineer = $w.Engineer; Last = (Get-LastServed $w.Engineer); Listed = (Test-Listed $w.Label $rules.Prefixes); First = $w.Queued } }
        elseif ($w.Queued -lt $engs[$w.Engineer].First) { $engs[$w.Engineer].First = $w.Queued }
    }
    $cands = @($engs.Values)
    if ($rules.Mode -eq 'native' -and @($cands | Where-Object { $_.Listed }).Count -gt 0) { $cands = @($cands | Where-Object { $_.Listed }) }
    $next = $cands | Sort-Object Last, @{ Expression = { -not $_.Listed } }, First | Select-Object -First 1
    $elder = @($all | Where-Object { $_.Engineer -eq $me.Engineer -and $_.Queued -lt $me.Queued }).Count
    if ($next.Engineer -eq $me.Engineer -and $elder -eq 0) { break }
    if ($idleTurns * $nap -ge 240) { Write-Host "QUEUE: '$Label' takes the slot: it has been free for $($idleTurns * $nap) s and the test whose turn it is has not taken it."; break }
    if ($idleTurns -eq 0) { Write-Host "QUEUE: '$Label' steps aside: it is the turn of '$($next.Engineer)' ($($all.Count) tests waiting, $($engs.Count) engineers; turns=$($rules.Mode))." }
    $mutex.ReleaseMutex(); $idleTurns++
    Start-Sleep $nap
}
if ($test) {
    New-Item -ItemType Directory -Force (Join-Path $benchRoot "bench-$Label") | Out-Null
    Set-Content -Path (Join-Path $benchRoot "bench-$Label\env.txt") -Value 'queue test'
    Add-Content -Path $test -Value ("START {0} {1:HH:mm:ss}" -f $Label, (Get-Date))
    Start-Sleep $Seconds
    Add-Content -Path $test -Value ("END   {0} {1:HH:mm:ss}" -f $Label, (Get-Date))
    $mutex.ReleaseMutex(); exit 0
}
# A timing test (its settings have VICTORY_AB=) waits for builds started through safe-build.ps1 to finish: a compiler
# beside it spoils the numbers. A lock is live while its file is younger than 3 minutes or its owner (the process id
# in the file name) is still running.
# A test on the lead's quiet list (quiet-labels.txt: label prefixes of runs that must be undisturbed) waits the same way.
$quietTest = $false
$quietFile = Join-Path $PSScriptRoot 'quiet-labels.txt'
if (Test-Path $quietFile) { foreach ($q in @(Get-Content $quietFile | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })) { if ($Label.StartsWith($q)) { $quietTest = $true } } }
if ($Set -match 'VICTORY_AB=' -or $quietTest) {
    $locks = Join-Path $PSScriptRoot 'build-locks'
    $told = $false
    # Starved jobs (lead, 2026-12-04): a safe-build job that has waited 20 minutes (its <pid>.wait marker is that
    # old and its process lives) gets up to 60 s of this test's patience to take its lock; then the lock holds the
    # test as before. Without this a job never saw the gap between two back-to-back timing tests.
    $gaveWay = 0
    while ($true) {
        $live = @(Get-ChildItem $locks -Filter '*.lock' -ErrorAction SilentlyContinue | Where-Object { (((Get-Date) - $_.LastWriteTime).TotalSeconds -lt 180) -or ($_.BaseName -match '^\d+$' -and (Get-Process -Id ([int]$_.BaseName) -ErrorAction SilentlyContinue)) }).Count
        if ($live -gt 0) {
            if (-not $told) { Write-Host "QUEUE: '$Label' is a timing test and waits for a build to finish (fault-sites\tools\build-locks)."; $told = $true }
            Start-Sleep 5; continue
        }
        $starved = @(Get-ChildItem $locks -Filter '*.wait' -ErrorAction SilentlyContinue | Where-Object { $_.BaseName -match '^\d+$' -and (Get-Process -Id ([int]$_.BaseName) -ErrorAction SilentlyContinue) -and ((Get-Date) - $_.CreationTime).TotalSeconds -ge 1200 }).Count
        if ($starved -gt 0 -and $gaveWay -lt 12) {
            if ($gaveWay -eq 0) { Write-Host "QUEUE: '$Label' gives way for up to a minute to $starved job(s) that have waited 20 minutes for a gap." }
            $gaveWay++; Start-Sleep 5; continue
        }
        break
    }
}
while (Get-Process victory -ErrorAction SilentlyContinue) { Start-Sleep 5 }
$extra = @('VICTORY_GRAPHICS_NO_BACK=1', 'VICTORY_STORE_BESIDE=1') + ($Set.Split(';') | Where-Object { $_ })
$names = $extra | ForEach-Object { $_.Split('=')[0] }
$base = Get-Content 'E:\crash\victory-scarlett-5080-runs\bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt' | Where-Object {
    $n = $_.Split('=')[0]
    $_ -and $n -notin @('VICTORY_AB', 'VICTORY_CAPTURE', 'VICTORY_DATA_DIR', 'VICTORY_GAME_DIR') -and $n -notin $names }
$more = ($base + $extra) -join ';'
$env:BENCH_SAVES = $Saves
# The harness cannot read a log with ANSI colour codes in it (result.json then says complete False and scene_at is
# empty). PowerShell callers have NO_COLOR set; a caller from Git Bash does not, so it is set here (2026-12-01).
$env:NO_COLOR = '1'
$console = $ConsoleProfile
$rt = if ($more -match 'VICTORY_BVH_BUILDER=1') { 'ON' } else { 'OFF' }
$info = 'Xbox ' + ($console -replace 'series-', 'Series ').ToUpper().Replace('SERIES','Series') + ' profile, ray tracing ' + $rt + ', save: ' + $Saves
$banner = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList ('-NoProfile -ExecutionPolicy Bypass -File E:/crash/victory-scarlett-5080-runs/fault-sites/tools/banner.ps1 -Who "' + $Who + '" -Label "' + $Label + '" -Info "' + $info + '" -Build ' + $Build + ' -Seconds ' + $Seconds + ' -Set "' + $Set + '"')
Write-Host "=== RUNNING: PORT TEST - Fable - round 30 build (stage 1 + told at submit) | $Label | $Set ==="
Set-Location 'E:\crash\victory-scarlett-5080'
& powershell -File scripts\play-3070.ps1 -Game E:\crash\game\game_scarlett_master.exe -GpuProfile RTX5080 -Console $console -WindowMax $Window -Bench $Label -BenchSeconds $Seconds -BenchmarkExecutable ('E:\crash\victory-scarlett-5080-runs\' + $Build + '\victory.exe') -More $more
if ($banner) { Stop-Process -Id $banner.Id -Force -ErrorAction SilentlyContinue }
$mutex.ReleaseMutex()
# (PC1's lines, added by the lead 2026-12-02) Start-up pipelines: what was still pending when play began and when the
# queue drained (play = result.json's scene_at - 5 s, as pb\pbcounts.py). Over 30 s = COLD START: the run's whole-run
# timing is not comparable. It only reads the finished run's files and prints one line; the slot is already free.
try {
    $bd = "E:\crash\victory-scarlett-5080-runs\bench-$Label"
    $res = Get-Content "$bd\result.json" -Raw | ConvertFrom-Json
    $play = [datetime]::ParseExact($res.scene_at.Substring(0, 19), 'MM/dd/yyyy HH:mm:ss', $null).AddSeconds(-5)
    $atPlay = $null; $drained = $null
    foreach ($l in [System.IO.File]::ReadLines("$bd\stderr.log")) {
        if (-not $l.Contains('pipelines pending: ')) { continue }
        $t = ([datetime]::ParseExact($l.Substring(0, 19), 'yyyy-MM-ddTHH:mm:ss', $null) - $play).TotalSeconds
        if ($t -le 0) { $atPlay = $l; continue }
        if ($l.Contains('pipelines pending: 0 distinct')) { $drained = [int]$t; break }
        if ($t -gt 300) { break }
    }
    if ($atPlay -and $atPlay.Contains('pipelines pending: 0 distinct')) { $drained = 0 }
    $p = if ($atPlay -match 'pipelines pending: (\d+) distinct.*?slow (\d+), workers busy (\d+) of (\d+)') { "pending $($Matches[1]) (slow lane $($Matches[2]), makers busy $($Matches[3]) of $($Matches[4]))" } else { 'no pending line before play' }
    $d = if ($null -ne $drained) { "queue drained at +$drained s" } else { 'queue NOT drained by +300 s' }
    $line = "PIPELINES AT PLAY ($Label): $p; $d"
    if ($null -eq $drained -or $drained -gt 30) { $line += " -- COLD START: start-up pipelines were still being made in play; whole-run timing of '$Label' is not comparable" }
    Write-Host $line
    Set-Content -Path "$bd\pipelines-at-play.txt" -Value $line -Encoding utf8
} catch { Write-Host "PIPELINES AT PLAY ($Label): not read ($($_.Exception.Message))" }
