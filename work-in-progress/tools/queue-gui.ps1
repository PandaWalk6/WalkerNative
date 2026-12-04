# Test queue viewer: a window that lists the test holding the game slot and every test waiting behind it.
# It only READS (the process list, the bench folders, the hold files). It starts, stops and reorders nothing.
#   powershell -File queue-gui.ps1              the window
#   powershell -File queue-gui.ps1 -Dump        print the queue once as text (no window)
#   powershell -File queue-gui.ps1 -Snapshot x.png   draw the window once into a picture and exit
# How the queue works: every test is one "powershell -File ...\run.ps1 <label> <seconds> ..." process. They wait on
# the Windows mutex 'victory-bench-lock'; the one that has it runs the game through scripts\play-3070.ps1 -Bench <label>.
# So the queue is read from the process list. A script that will start more tests later (a series) shows only the test
# it has started so far: the later ones do not exist as processes yet.
param([switch]$Dump, [string]$Snapshot = '')

$root = 'E:\crash\victory-scarlett-5080-runs'
$tools = Join-Path $root 'fault-sites\tools'
$startup = 170          # seconds a test needs on top of its measured length: loading, the 60 s settle, shutdown (rough)
$mutex = New-Object System.Threading.Mutex($false, 'victory-bench-lock')

function Get-Arg([string]$cl, [string]$name, [string]$default) {
    if ($cl -match ('(?i)\s-' + $name + '\s+"([^"]*)"')) { return $Matches[1] }
    if ($cl -match ('(?i)\s-' + $name + "\s+'([^']*)'")) { return $Matches[1] }
    if ($cl -match ('(?i)\s-' + $name + '\s+(\S+)')) { return $Matches[1] }
    return $default
}

# The queue's rules live in run.ps1 and queue-priority.txt; this window only mirrors them to show the expected order:
# engineers take turns, one test each (engineer = the label up to the first '-'); the slot goes to the engineer whose
# last test started longest ago; among equals a listed (native) engineer first, then whoever has waited longest.
# "turns=native" in the file: listed engineers take turns and the others run only while no listed test waits.
$prioFile = Join-Path $tools 'queue-priority.txt'
function Get-QueueRules {
    $lines = @(); if (Test-Path $prioFile) { $lines = @(Get-Content $prioFile -ErrorAction SilentlyContinue | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') }) }
    $mode = 'all'; foreach ($x in $lines) { if ($x -match '^turns\s*=\s*(\w+)$') { $mode = $Matches[1].ToLower() } }
    $next = @(); $first = @()
    foreach ($x in $lines) { if ($x -match '^next\s*=\s*(\S+)$') { $next += $Matches[1] } elseif ($x -match '^first\s*=\s*(\S+)$') { $first += $Matches[1] } }
    [pscustomobject]@{ Mode = $mode; Prefixes = @($lines | Where-Object { -not $_.Contains('=') }); Next = $next; First = $first }
}
function Get-Engineer([string]$l) { ($l -split '-')[0].ToLower() }
function Test-Listed([string]$l, $prefixes) { foreach ($pf in $prefixes) { if ($l.StartsWith($pf)) { return $true } }; return $false }
function Get-LastServed([string]$g) {
    $t = [datetime]::MinValue
    foreach ($d in @(Get-ChildItem $root -Directory -Filter "bench-$g-*" -ErrorAction SilentlyContinue)) {
        if ($d.CreationTime -gt $t) { $t = $d.CreationTime }
        $e = Join-Path $d.FullName 'env.txt'; if (Test-Path $e) { $w = (Get-Item $e).LastWriteTime; if ($w -gt $t) { $t = $w } }
    }
    $t
}

function Get-SaveName([string]$s) {
    switch ($s) { 'bench-saves' { 'prison (indoors)' } 'bench-saves-mandy' { 'open world' } default { $s } }
}

function Get-QueueState {
    $now = Get-Date
    $ps = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe' OR Name='pwsh.exe'" -ErrorAction SilentlyContinue)
    $rules = Get-QueueRules

    # The test that has the game: the play script's -Bench label.
    $benchNow = $null; $benchSince = $null
    foreach ($p in $ps) {
        $cl = [string]$p.CommandLine
        if ($cl -match 'play-3070\.ps1' -and $cl -match '(?i)\s-Bench\s+["'']?([^\s"'']+)') { $benchNow = $Matches[1]; $benchSince = $p.CreationDate }
    }

    $held = Test-Path (Join-Path $tools 'hold-runs.txt')
    $reservedFile = Join-Path $tools 'slot-reserved.txt'
    $reserved = if (Test-Path $reservedFile) { (Get-Content $reservedFile -TotalCount 1).Trim() } else { '' }

    $entries = @()
    foreach ($p in $ps) {
        $cl = [string]$p.CommandLine
        # (Lead, 2026-12-03) Tests started through route-run.ps1 (the owner's recorded route) wait inside that script:
        # they are tests in the queue like any other, and were not shown.
        $viaRoute = $cl -match 'route-run\.ps1'
        if ($viaRoute) { $cl = $cl -replace 'route-run\.ps1', 'run.ps1' }
        $i = $cl.IndexOf('run.ps1', [StringComparison]::OrdinalIgnoreCase)
        if ($i -le 0) { continue }
        if ('\/ "'.IndexOf($cl[$i - 1]) -lt 0) { continue }                 # run.ps1 itself, not xyz-run.ps1
        if ($cl.Substring(0, $i) -match '[;&\$\{\|]') { continue }          # a script body that mentions run.ps1
        $after = $cl.Substring($i + 7)
        $label = $null; $secs = 150
        if ($after -match '^["'']?\s+["'']?([^\s"'']+)["'']?(?:\s+["'']?(\d+)\b)?') {
            $label = $Matches[1]; if ($Matches[2]) { $secs = [int]$Matches[2] }
        }
        if (-not $label -or $label.StartsWith('-')) { $label = Get-Arg $cl 'Label' $null; $secs = [int](Get-Arg $cl 'Seconds' '150') }
        if (-not $label -or $label -match '\$' -or $label.StartsWith('qtest-')) { continue }
        if ($viaRoute) { $secs = [int](Get-Arg $cl 'Seconds' '600') }
        $state = if ($label -eq $benchNow) { 'RUNNING' } elseif ($held -and -not $label.StartsWith('pool-')) { 'ON HOLD' } else { 'WAITING' }
        $who = Get-Arg $cl 'Who' '(not given)'
        $more = ''
        if ($cl -match 'VICTORY_BVH_BUILDER=1') { $more = 'ray tracing on' }
        if ($cl -match 'VICTORY_CAPTURE=') { $more = (@($more, 'pictures') | Where-Object { $_ }) -join ', ' }
        if ($cl -match 'VICTORY_AB=') { $more = (@($more, 'timing A/B') | Where-Object { $_ }) -join ', ' }
        $entries += [pscustomobject]@{
            State = $state; Label = $label; Who = $who; Seconds = $secs
            Console = ((Get-Arg $cl 'ConsoleProfile' 'series-s') -replace '^series-', 'Series ').Replace('Series s', 'Series S').Replace('Series x', 'Series X')
            Save = Get-SaveName (Get-Arg $cl 'Saves' 'bench-saves-mandy')
            Build = Get-Arg $cl 'Build' 'candidate-5080-ledger'
            Kind = $more; Queued = $p.CreationDate; Pid = $p.ProcessId; When = ''; Order = 0
            Engineer = (Get-Engineer $label); Listed = (Test-Listed $label $rules.Prefixes); Priority = ''
        }
    }
    # The order the rule will produce: play the turns forward from when each engineer was last served.
    $ruleSince = (Get-Item (Join-Path $tools 'run.ps1')).LastWriteTime
    $running = @($entries | Where-Object { $_.State -eq 'RUNNING' })
    $pending = New-Object System.Collections.ArrayList
    foreach ($e in @($entries | Where-Object { $_.State -ne 'RUNNING' } | Sort-Object Queued)) { [void]$pending.Add($e) }
    $last = @{}
    foreach ($e in $pending) { if (-not $last.ContainsKey($e.Engineer)) { $last[$e.Engineer] = Get-LastServed $e.Engineer } }
    $clock = $now
    foreach ($e in $running) { $last[$e.Engineer] = $clock }
    $ordered = @($running)
    # Tests the lead moved up come before the turns: next=<label> in the file's order, then first=<prefix>, oldest first.
    $movedUp = @{}
    foreach ($n in $rules.Next) { $hit = @($pending | Where-Object { $_.Label -eq $n }); if ($hit.Count) { $ordered += $hit[0]; $movedUp[$hit[0].Label] = $true; $pending.Remove($hit[0]); $clock = $clock.AddSeconds(1); $last[$hit[0].Engineer] = $clock } }
    foreach ($e in @($pending | Where-Object { Test-Listed $_.Label $rules.First })) { $ordered += $e; $movedUp[$e.Label] = $true; $pending.Remove($e); $clock = $clock.AddSeconds(1); $last[$e.Engineer] = $clock }
    while ($pending.Count -gt 0) {
        $engs = @{}
        foreach ($e in $pending) { if (-not $engs.ContainsKey($e.Engineer)) { $engs[$e.Engineer] = [pscustomobject]@{ Engineer = $e.Engineer; Last = $last[$e.Engineer]; Listed = $e.Listed; First = $e.Queued } } }
        $cands = @($engs.Values)
        if ($rules.Mode -eq 'native' -and @($cands | Where-Object { $_.Listed }).Count -gt 0) { $cands = @($cands | Where-Object { $_.Listed }) }
        $next = $cands | Sort-Object Last, @{ Expression = { -not $_.Listed } }, First | Select-Object -First 1
        $pick = @($pending | Where-Object { $_.Engineer -eq $next.Engineer })[0]
        $ordered += $pick; $pending.Remove($pick)
        $clock = $clock.AddSeconds(1); $last[$pick.Engineer] = $clock
    }
    $entries = $ordered
    foreach ($e in $entries) {
        $e.Priority = if ($movedUp.ContainsKey($e.Label)) { 'moved up by the lead' } elseif ($e.Listed) { 'native' } else { '' }
        if ($e.State -ne 'RUNNING' -and $e.Queued -lt $ruleSince) { $e.Priority = (@($e.Priority, 'queued under the old rule') | Where-Object { $_ }) -join ', ' }
    }

    # Is the slot taken? (Taking the free mutex for an instant and giving it straight back disturbs nobody.)
    $slotHeld = $true
    try { if ($mutex.WaitOne(0)) { $slotHeld = $false; $mutex.ReleaseMutex() } }
    catch [System.Threading.AbandonedMutexException] { $slotHeld = $false; try { $mutex.ReleaseMutex() } catch { } }
    catch { }
    $game = Get-Process victory -ErrorAction SilentlyContinue | Select-Object -First 1
    $compiling = [bool](Get-Process cargo, rustc -ErrorAction SilentlyContinue)

    $t = $now; $n = 0
    foreach ($e in $entries) {
        $n++; $e.Order = $n
        $len = $e.Seconds + $startup
        if ($e.State -eq 'RUNNING') {
            $left = [Math]::Max(20, $len - ($now - $benchSince).TotalSeconds)
            $t = $now.AddSeconds($left)
            $e.When = 'started {0:HH:mm}, ends about {1:HH:mm}' -f $benchSince, $t
        } elseif ($e.State -eq 'ON HOLD') {
            $e.When = 'held since {0:HH:mm} (hold file)' -f $e.Queued
        } else {
            $e.When = 'starts about {1:HH:mm} (queued {0:HH:mm})' -f $e.Queued, $t
            $t = $t.AddSeconds($len)
        }
    }
    $waiting = @($entries | Where-Object { $_.State -ne 'RUNNING' }).Count

    # (Lead, 2026-12-04, the owner asked "is job q stuck again?" during a build window.) Say how many builds are left.
    $locksLive = @(Get-ChildItem (Join-Path $PSScriptRoot 'build-locks') -Filter '*.lock' -ErrorAction SilentlyContinue | Where-Object { $_.BaseName -match '^\d+$' -and (Get-Process -Id ([int]$_.BaseName) -ErrorAction SilentlyContinue) }).Count
    $slot = if ($benchNow) { "IN THE GAME NOW: $benchNow" }
            elseif ($locksLive -gt 0) { "NOT STUCK - BUILDS ARE COMPILING: $locksLive left, one at a time. No game runs meanwhile; the tests below start when the builds finish." }
            elseif ($slotHeld -and $compiling) { 'SLOT HELD by a build (an engineer is compiling; the next test starts when it lets go)' }
            elseif ($slotHeld) { 'SLOT HELD, no game yet (a test is starting, or an engineer holds it for an analysis job)' }
            elseif ($game) { 'THE GAME IS RUNNING outside the test queue (your own launcher?)' }
            else { 'SLOT FREE' }
    $line2 = '{0} waiting' -f $waiting
    $line2 += if ($rules.Mode -eq 'native') { '   |   native engineers take turns; the others run when no native test waits' } else { '   |   engineers take turns, one test each' }
    if ($waiting -gt 0 -or $benchNow) { $line2 += '   |   queue empty at about {0:HH:mm}' -f $t }
    if ($held) { $line2 += '   |   HOLD FILE PRESENT: new tests wait' }
    if ($reserved) { $line2 += "   |   SLOT RESERVED for labels '$reserved*'" }
    if ($compiling -and $benchNow) { $line2 += '   |   a compiler is running beside the test' }
    [pscustomobject]@{ Slot = $slot; Line2 = $line2; Entries = $entries; Running = [bool]$benchNow; At = $now }
}

# (Lead, 2026-12-03, after the owner asked why the queue was empty while a series of tests was lined up.) Tests a
# running series WILL start are not processes yet, so the list above cannot show them. A series may write them to
# planned-runs.txt beside this script, one a line:  label;seconds;console;save;build;note   ('#' lines are comments).
# They are shown as PLANNED until a test folder of that label exists. Read only, like the rest.
# (Lead, 2026-12-03, the owner asked for one short sentence on what each job is doing or testing.) job-notes.txt
# beside this script, one a line:  <label or prefix*>;<one sentence>   ('#' lines are comments). An exact label wins,
# then the longest prefix; without a match the planned list's note or the test's own -Who text is shown.
function Get-JobNote([string]$label, [string]$fallback = '') {
    $file = Join-Path $PSScriptRoot 'job-notes.txt'
    $best = ''; $bestLen = -1
    if (Test-Path $file) {
        foreach ($line in @(Get-Content $file -ErrorAction SilentlyContinue)) {
            $line = $line.Trim()
            if (-not $line -or $line.StartsWith('#')) { continue }
            $p = $line -split ';', 2
            if ($p.Count -lt 2) { continue }
            $pat = $p[0].Trim()
            if ($pat -eq $label) { return $p[1].Trim() }
            if ($pat.EndsWith('*') -and $label.StartsWith($pat.TrimEnd('*')) -and $pat.Length -gt $bestLen) { $best = $p[1].Trim(); $bestLen = $pat.Length }
        }
    }
    if ($best) { return $best }
    if ($fallback -and $fallback -ne '(not given)' -and $fallback -ne 'started by a series') { return $fallback }
    ''
}

function Get-Planned($entries, [string]$slot = '') {
    $file = Join-Path $PSScriptRoot 'planned-runs.txt'
    $known = @($entries | ForEach-Object { $_.Label })
    $out = @(); $n = 0
    # A series that calls run.ps1 inside its own script has no 'run.ps1 <label>' process, so the test in the game is
    # named in the top line only: give it a row too.
    if ($slot -match '^IN THE GAME NOW: (\S+)' -and -not (@($entries | Where-Object { $_.State -eq 'RUNNING' }).Count)) {
        $now = $Matches[1]
        $out += [pscustomobject]@{ Order = '1'; State = 'RUNNING'; Priority = ''; Label = $now; Who = 'started by a series'; Console = ''; Save = ''
                                   Seconds = 0; Build = ''; Kind = 'in a series'; When = 'in the game now' }
        $known += $now
    }
    if (-not (Test-Path $file)) { return @($out) }
    foreach ($line in @(Get-Content $file -ErrorAction SilentlyContinue)) {
        $line = $line.Trim()
        if (-not $line -or $line.StartsWith('#')) { continue }
        $p = $line -split ';', 6
        $label = $p[0].Trim()
        if (-not $label -or $known -contains $label) { continue }
        if (Test-Path (Join-Path $root "bench-$label")) { continue }
        $n++
        $sec = 0; if ($p.Count -gt 1) { [void][int]::TryParse($p[1].Trim(), [ref]$sec) }
        $out += [pscustomobject]@{
            Order = "p$n"; State = 'PLANNED'; Priority = ''; Label = $label
            Who = $(if ($p.Count -gt 5) { $p[5].Trim() } else { '' })
            Console = $(if ($p.Count -gt 2) { $p[2].Trim() } else { '' }); Save = $(if ($p.Count -gt 3) { $p[3].Trim() } else { '' })
            Seconds = $sec; Build = $(if ($p.Count -gt 4) { $p[4].Trim() } else { '' }); Kind = 'in a series'; When = 'after the tests above'
        }
    }
    @($out)
}

function Get-Finished {
    $out = @()
    $dirs = Get-ChildItem $root -Directory -Filter 'bench-*' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 40
    foreach ($d in $dirs) {
        $r = Join-Path $d.FullName 'result.json'
        if (-not (Test-Path $r)) { continue }
        try { $j = Get-Content $r -Raw | ConvertFrom-Json } catch { continue }
        $out += [pscustomobject]@{ At = (Get-Item $r).LastWriteTime; Label = $d.Name.Substring(6); Fps = $j.fps; Ms = $j.frame_ms; Complete = $j.complete; Exit = $j.game_exit_code }
    }
    @($out | Sort-Object At -Descending | Select-Object -First 8)
}

function Format-Finished($rows) {
    if (-not $rows -or @($rows).Count -eq 0) { return 'Recently finished: none found' }
    $lines = @('Recently finished (newest first; whole-run average, test build, small window):')
    foreach ($r in $rows) {
        $ok = if ($r.Complete -and $r.Exit -eq 0) { 'complete' } elseif ($r.Complete) { "complete, exit code $($r.Exit)" } else { 'NOT COMPLETE' }
        $note = Get-JobNote $r.Label ''; if ($note.Length -gt 96) { $note = $note.Substring(0, 93) + '...' }
        $lines += ('  {0:HH:mm}  {1,-28} {2,5:n1} fps  {3,5:n1} ms   {4,-13} {5}' -f $r.At, $r.Label, [double]$r.Fps, [double]$r.Ms, $ok, $note)
    }
    $lines -join "`r`n"
}

if ($Dump) {
    $q = Get-QueueState
    $planned = @(Get-Planned $q.Entries $q.Slot)
    $q.Slot; $q.Line2 + $(if (@($planned | Where-Object { $_.State -eq 'PLANNED' }).Count) { "   |   $(@($planned | Where-Object { $_.State -eq 'PLANNED' }).Count) more planned by a running series" } else { '' }); ''
    (@($q.Entries) + $planned) | Format-Table Order, State, Label, @{ n = 'What it is doing or testing'; e = { Get-JobNote $_.Label $_.Who } }, Seconds, Build, When -AutoSize -Wrap | Out-String -Width 230
    Format-Finished (Get-Finished)
    return
}

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# When this script is started with a hidden console (the launcher does that), Windows also hides the first window the
# process shows. So the window is shown a second time, explicitly, once it exists.
Add-Type -Namespace QueueGui -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);'
[Windows.Forms.Application]::EnableVisualStyles()
$f = New-Object Windows.Forms.Form
$f.Text = 'Test queue - one game at a time'
$f.Size = New-Object Drawing.Size(1380, 680)
$f.MinimumSize = New-Object Drawing.Size(760, 320)
$f.StartPosition = 'CenterScreen'
$f.Font = New-Object Drawing.Font('Segoe UI', 10)

$top = New-Object Windows.Forms.Label
$top.Dock = 'Top'; $top.Height = 66; $top.Padding = New-Object Windows.Forms.Padding(10, 8, 10, 4)
$top.Font = New-Object Drawing.Font('Segoe UI', 12, [Drawing.FontStyle]::Bold)

$lv = New-Object Windows.Forms.ListView
$lv.Dock = 'Fill'; $lv.View = 'Details'; $lv.FullRowSelect = $true; $lv.ShowItemToolTips = $true; $lv.HeaderStyle = 'Nonclickable'; $lv.HideSelection = $true
$cols = @(@('#', 34), @('State', 84), @('Test', 190), @('When', 196), @('What it is doing or testing', 620), @('Console', 66), @('Length', 54), @('Build', 104))
foreach ($c in $cols) { [void]$lv.Columns.Add($c[0], $c[1]) }
# The 'Whose' column takes whatever width is left, so nothing needs sideways scrolling.
function Resize-Columns {
    $other = 0; for ($k = 0; $k -lt $lv.Columns.Count; $k++) { if ($k -ne 4) { $other += $lv.Columns[$k].Width } }
    $lv.Columns[4].Width = [Math]::Max(140, $lv.ClientSize.Width - $other - 4)
}
$lv.Add_Resize({ Resize-Columns })

$done = New-Object Windows.Forms.Label
$done.Dock = 'Bottom'; $done.Height = 172; $done.Padding = New-Object Windows.Forms.Padding(10, 6, 10, 2)
$done.Font = New-Object Drawing.Font('Consolas', 9)

$bar = New-Object Windows.Forms.Panel
$bar.Dock = 'Bottom'; $bar.Height = 30
$chk = New-Object Windows.Forms.CheckBox
$chk.Text = 'Keep this window on top'; $chk.AutoSize = $true; $chk.Location = New-Object Drawing.Point(10, 5)
$chk.Add_CheckedChanged({ $f.TopMost = $chk.Checked })
$note = New-Object Windows.Forms.Label
$note.AutoSize = $true; $note.Location = New-Object Drawing.Point(210, 7); $note.ForeColor = [Drawing.Color]::DimGray
$bar.Controls.Add($chk); $bar.Controls.Add($note)

$f.Controls.Add($lv); $f.Controls.Add($done); $f.Controls.Add($bar); $f.Controls.Add($top)
$lv.BringToFront()

$script:tick = 0
function Update-Window {
    try {
        $q = Get-QueueState
        $planned = @(Get-Planned $q.Entries $q.Slot)
        $top.Text = $q.Slot + "`r`n" + $q.Line2 + $(if (@($planned | Where-Object { $_.State -eq 'PLANNED' }).Count) { "   |   $(@($planned | Where-Object { $_.State -eq 'PLANNED' }).Count) more planned by a running series" } else { '' })
        $top.ForeColor = if ($q.Running) { [Drawing.Color]::FromArgb(0, 110, 40) } elseif ($q.Slot -like 'SLOT FREE*') { [Drawing.Color]::DimGray } else { [Drawing.Color]::FromArgb(170, 90, 0) }
        $lv.BeginUpdate()
        $lv.Items.Clear()
        foreach ($e in $q.Entries) {
            $it = New-Object Windows.Forms.ListViewItem([string]$e.Order)
            $noteText = Get-JobNote $e.Label $e.Who; $it.ToolTipText = $noteText
            foreach ($v in @($e.State, $e.Label, $e.When, $noteText, $e.Console, ('{0}:{1:d2}' -f [int][Math]::Floor($e.Seconds / 60), ($e.Seconds % 60)), $e.Build)) { [void]$it.SubItems.Add([string]$v) }
            if ($e.State -eq 'RUNNING') { $it.BackColor = [Drawing.Color]::FromArgb(214, 245, 214); $it.Font = New-Object Drawing.Font($f.Font, [Drawing.FontStyle]::Bold) }
            elseif ($e.State -eq 'ON HOLD') { $it.BackColor = [Drawing.Color]::FromArgb(255, 236, 200) }
            [void]$lv.Items.Add($it)
        }
        foreach ($e in $planned) {
            $it = New-Object Windows.Forms.ListViewItem([string]$e.Order)
            $noteText = Get-JobNote $e.Label $e.Who; $it.ToolTipText = $noteText
            foreach ($v in @($e.State, $e.Label, $e.When, $noteText, $e.Console, ('{0}:{1:d2}' -f [int][Math]::Floor($e.Seconds / 60), ($e.Seconds % 60)), $e.Build)) { [void]$it.SubItems.Add([string]$v) }
            if ($e.State -eq 'RUNNING') { $it.BackColor = [Drawing.Color]::FromArgb(214, 245, 214); $it.Font = New-Object Drawing.Font($f.Font, [Drawing.FontStyle]::Bold) } else { $it.ForeColor = [Drawing.Color]::DimGray }
            [void]$lv.Items.Add($it)
        }
        if ($q.Entries.Count -eq 0 -and $planned.Count -eq 0) { [void]$lv.Items.Add((New-Object Windows.Forms.ListViewItem(@('', '', 'no tests queued')))) }
        $lv.EndUpdate()
        Resize-Columns
        if ($script:tick % 10 -eq 0) { $done.Text = Format-Finished (Get-Finished) }
        $note.Text = 'Updated {0:HH:mm:ss}. Engineers take turns, one test each (queue-priority.txt). Start times are estimates. A series shows only the test it has started.' -f $q.At
        $script:tick++
    } catch { $note.Text = 'Could not read the queue: ' + $_.Exception.Message }
}

$timer = New-Object Windows.Forms.Timer; $timer.Interval = 3000
$timer.Add_Tick({ Update-Window })
$f.Add_Shown({
    if (-not $Snapshot) { [void][QueueGui.Win]::ShowWindow($f.Handle, 1); [void][QueueGui.Win]::SetForegroundWindow($f.Handle) }
    Resize-Columns
    Update-Window
    if ($Snapshot) {
        [Windows.Forms.Application]::DoEvents()
        $bmp = New-Object Drawing.Bitmap($f.Width, $f.Height)
        $f.DrawToBitmap($bmp, (New-Object Drawing.Rectangle(0, 0, $f.Width, $f.Height)))
        $bmp.Save($Snapshot); $bmp.Dispose(); $f.Close()
    } else { $timer.Start() }
})
[Windows.Forms.Application]::Run($f)
