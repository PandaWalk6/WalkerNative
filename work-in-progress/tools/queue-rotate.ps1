# queue-rotate.ps1 (lead, 2026-12-04): the owner's rule "take turns one test each prio".
# Three classes take turns, one test each: DLSS (dl-), stutter and fps (pw- mk- nt- tb- tp- nm- tn-), ray tracing (rt-).
# Whenever queue-priority.txt has no next= line, this writes one for the oldest waiting test of the class whose turn
# it is (skipping a class with nothing waiting). run.ps1 removes the line when that test takes the slot.
# Stop it by deleting queue-rotate.on beside this script. It only ever appends a next= line; it starts or stops nothing.
param([string]$First = 'rt')
$tools = $PSScriptRoot
$prio = Join-Path $tools 'queue-priority.txt'
$on = Join-Path $tools 'queue-rotate.on'
Set-Content -Path $on -Value ("started {0:HH:mm:ss}" -f (Get-Date)) -Encoding ascii
$classes = [ordered]@{ dl = @('dl-'); perf = @('pw-', 'nt-', 'mk-', 'tb-', 'tp-', 'nm-', 'tn-'); rt = @('rt-') }
$order = @('dl', 'perf', 'rt')
$i = [array]::IndexOf($order, $First); if ($i -lt 0) { $i = 0 }
$lastGiven = ''
# Pairs (the owner: "unless a test explicitly needs more than 1 in a row to work"): queue-pairs.txt beside this
# script, one a line,  first-label;second-label  ('#' comments). When the first of a pair has been given its turn, the
# second goes next whatever its class, and the rotation carries on after it.
$pairsFile = Join-Path $tools 'queue-pairs.txt'
$forced = ''
while (Test-Path $on) {
    try {
        $lines = @(Get-Content $prio -ErrorAction Stop)
        $hasNext = @($lines | Where-Object { $_ -match '^next\s*=' }).Count -gt 0
        if (-not $hasNext) {
            $waiting = @()
            foreach ($p in @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue)) {
                $cl = [string]$p.CommandLine
                if ($cl -match '\\run\.ps1["'']?\s+["'']?([^\s"'']+)') { $waiting += [pscustomobject]@{ Label = $Matches[1]; Queued = $p.CreationDate } }
            }
            # the test now in the game is a run.ps1 process too: leave it out
            $inGame = ''
            $g = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -match 'play-3070\.ps1' -and $_.CommandLine -match '-Bench\s+["'']?([^\s"'']+)' } | Select-Object -First 1
            if ($g -and $g.CommandLine -match '-Bench\s+["'']?([^\s"'']+)') { $inGame = $Matches[1] }
            $waiting = @($waiting | Where-Object { $_.Label -ne $inGame -and $_.Label -ne $lastGiven })
            if ($forced -and @($waiting | Where-Object { $_.Label -eq $forced }).Count) {
                Add-Content -Path $prio -Value ("next=" + $forced) -Encoding ascii
                $lastGiven = $forced; $forced = ''
                Start-Sleep 10; continue
            }
            for ($k = 0; $k -lt $order.Count; $k++) {
                $c = $order[($i + $k) % $order.Count]
                # inside a class the engineers take turns: the one whose last test started longest ago goes first
                # (newest bench-<prefix>* folder), then the class's prefix order, then the oldest waiting test.
                $runs = Split-Path -Parent (Split-Path -Parent $tools)
                $mine = @($waiting | Where-Object { $l = $_.Label; @($classes[$c] | Where-Object { $l.StartsWith($_) }).Count -gt 0 } | Sort-Object @{ Expression = { $pf = ($_.Label -split '-')[0]; $t = [datetime]::MinValue; foreach ($d in @(Get-ChildItem $runs -Directory -Filter ("bench-$pf-*") -ErrorAction SilentlyContinue)) { if ($d.CreationTime -gt $t) { $t = $d.CreationTime } }; $t } }, @{ Expression = { $l = $_.Label; $n = 99; for ($q = 0; $q -lt $classes[$c].Count; $q++) { if ($l.StartsWith($classes[$c][$q])) { $n = $q; break } }; $n } }, Queued)
                if ($mine.Count) {
                    Add-Content -Path $prio -Value ("next=" + $mine[0].Label) -Encoding ascii
                    $lastGiven = $mine[0].Label
                    if (Test-Path $pairsFile) { foreach ($pl in @(Get-Content $pairsFile | Where-Object { $_ -and -not $_.StartsWith('#') })) { $ab = $pl.Split(';'); if ($ab.Count -ge 2 -and $ab[0].Trim() -eq $lastGiven) { $forced = $ab[1].Trim() } } }
                    $i = ($i + $k + 1) % $order.Count
                    break
                }
            }
        }
    } catch { }
    Start-Sleep 10
}
