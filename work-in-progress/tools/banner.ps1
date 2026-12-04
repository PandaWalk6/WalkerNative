# Always-on-top info panel for a test run of the game. Started and closed by run.ps1 / run-measure.ps1.
# It only READS (the game's window title, its log file, process counters, nvidia-smi); it draws in its own window,
# never inside the game, so captures and the picture are untouched.
param([string]$Who, [string]$Label, [string]$Build, [string]$Set, [string]$Info, [int]$Seconds = 0)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$log = "E:\crash\victory-scarlett-5080-runs\bench-$Label\stderr.log"
$f = New-Object Windows.Forms.Form
$f.FormBorderStyle = 'None'; $f.TopMost = $true; $f.ShowInTaskbar = $false; $f.StartPosition = 'Manual'
$f.BackColor = [Drawing.Color]::FromArgb(14, 14, 14); $f.Opacity = 0.90
$f.Size = New-Object Drawing.Size(760, 420)
$area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$f.Location = New-Object Drawing.Point(($area.Right - $f.Width - 8), ($area.Top + 8))
$l = New-Object Windows.Forms.Label
$l.Dock = 'Fill'; $l.ForeColor = [Drawing.Color]::White; $l.Font = New-Object Drawing.Font('Consolas', 10)
$l.Padding = New-Object Windows.Forms.Padding(8, 6, 8, 6)
$f.Controls.Add($l)
# The A/B line: which arm of a comparison is on screen now. A = baseline (the switch off), B = the change on.
$ab = New-Object Windows.Forms.Label
$ab.Dock = 'Bottom'; $ab.Height = 46; $ab.ForeColor = [Drawing.Color]::Gray; $ab.Font = New-Object Drawing.Font('Consolas', 16, [Drawing.FontStyle]::Bold)
$ab.Padding = New-Object Windows.Forms.Padding(8, 6, 8, 6)
$f.Controls.Add($ab)
$l.BringToFront()
# From the test's settings: VICTORY_AB=<seconds>,<switch>[,<switch>...]. The layer changes arm every <seconds> and
# writes one summary line as each phase ENDS; the arm on screen now is worked out from that line's time and the clock,
# so this panel adds nothing to the game. VICTORY_NOOP_PHASE = phases that change nothing: the whole run is one arm.
$abSeconds = 0; $abSwitches = @()
if ($Set -match 'VICTORY_AB=(\d+),([^;]+)') { $abSeconds = [int]$Matches[1]; $abSwitches = @($Matches[2].Split(',') | Where-Object { $_ }) }
$abNoop = ($abSwitches.Count -eq 1 -and $abSwitches[0] -eq 'VICTORY_NOOP_PHASE')

$s = @{ fps = '-'; ms = '-'; draws = '-'; worst = 0.0; hist = New-Object System.Collections.ArrayList
        prep = '-'; copies = '-'; copyMB = '-'; tex = '-'; onGpu = '-'; dropped = '-'; making = '-'
        phase = '-'; abAt = $null; abPhase = -1; stale = '-'; ask = '-'; faults = '-'; vramUse = '-'; vramBudget = '-'
        gpuUtil = '-'; gpuMem = '-'; gpuTemp = '-'; ram = '-'; free = '-'; commit = '-'; cpuGame = '-'; cpuPc = '-'
        pos = 0L; sceneAt = $null; lastCpu = $null; lastAt = $null; tick = 0; cost = 0.0; seen = $false; born = Get-Date }
$cores = [Environment]::ProcessorCount
try { $pc = New-Object System.Diagnostics.PerformanceCounter('Processor', '% Processor Time', '_Total'); [void]$pc.NextValue() } catch { $pc = $null }
$setShort = ($Set -split ';' | Where-Object { $_ } | ForEach-Object { $_ -replace '^VICTORY_', '' }) -join '  '

function Read-NewLog {
    if (-not (Test-Path $log)) { return }
    try {
        $fs = New-Object IO.FileStream($log, 'Open', 'Read', 'ReadWrite')
        if ($fs.Length -lt $s.pos) { $s.pos = 0 }
        if ($fs.Length - $s.pos -gt 400000) { $s.pos = $fs.Length - 400000 }
        [void]$fs.Seek($s.pos, 'Begin')
        $buf = New-Object byte[] ($fs.Length - $s.pos)
        [void]$fs.Read($buf, 0, $buf.Length); $s.pos = $fs.Length; $fs.Close()
        $t = [Text.Encoding]::UTF8.GetString($buf)
    } catch { return }
    $m = [regex]::Matches($t, '([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms [\d.]+ MB; ([\d.]+) on the GPU.*?dropped (\d+) without a host pipeline \((\d+) being made\)')
    if ($m.Count) { $g = $m[$m.Count - 1].Groups; $s.prep = $g[3].Value; $s.copies = $g[4].Value; $s.copyMB = $g[5].Value; $s.tex = $g[6].Value; $s.onGpu = $g[7].Value; $s.dropped = $g[8].Value; $s.making = $g[9].Value }
    $m = [regex]::Matches($t, 'A/B phase (\d+) bits \d+ on \[([^\]]*)\]: \d+ frames, mean [\d.]+ ms, median ([\d.]+)')
    if ($m.Count) { $g = $m[$m.Count - 1].Groups; $on = if ($g[2].Value) { ($g[2].Value -replace 'VICTORY_', '') } else { 'all off' }; $s.phase = "last phase $($g[1].Value): $on, median $($g[3].Value) ms" }
    $m = [regex]::Matches($t, '(\d{4}-\d\d-\d\dT[\d:.]+Z)\s+INFO victory_gpu::ab: A/B phase (\d+) bits \d+ on')
    if ($m.Count) { $g = $m[$m.Count - 1].Groups; try { $s.abAt = [DateTimeOffset]::Parse($g[1].Value).UtcDateTime; $s.abPhase = [int]$g[2].Value } catch { } }
    $m = [regex]::Matches($t, 'told check[^\n]*?stale ranges (\d+)'); if ($m.Count) { $s.stale = $m[$m.Count - 1].Groups[1].Value }
    $m = [regex]::Matches($t, 'kernel askings ([\d.]+) \(([\d.]+) MiB asked\), guard faults ([\d.]+)'); if ($m.Count) { $g = $m[$m.Count - 1].Groups; $s.ask = "$($g[1].Value) ($($g[2].Value) MiB)"; $s.faults = $g[3].Value }
    $m = [regex]::Matches($t, "the card's own: budget (\d+) MB, in use (\d+) MB"); if ($m.Count) { $g = $m[$m.Count - 1].Groups; $s.vramBudget = $g[1].Value; $s.vramUse = $g[2].Value }
}

$t = New-Object Windows.Forms.Timer; $t.Interval = 1000
$t.Add_Tick({
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $s.tick++
    $game = Get-Process victory -ErrorAction SilentlyContinue | Sort-Object WorkingSet64 -Descending | Select-Object -First 1
    if ($game) {
        $s.seen = $true
        if ($game.MainWindowTitle -match '([\d.]+) FPS \| ([\d.]+) ms \| (\d+) draws') {
            $s.fps = $Matches[1]; $s.ms = $Matches[2]; $s.draws = $Matches[3]
            [void]$s.hist.Add([double]$Matches[2]); while ($s.hist.Count -gt 30) { $s.hist.RemoveAt(0) }
            $s.worst = ($s.hist | Measure-Object -Maximum).Maximum
        }
        $now = Get-Date; $cpu = $game.TotalProcessorTime.TotalSeconds
        if ($s.lastAt) { $dt = ($now - $s.lastAt).TotalSeconds; if ($dt -gt 0) { $s.cpuGame = '{0:n0}' -f (100 * ($cpu - $s.lastCpu) / $dt / $cores) } }
        $s.lastAt = $now; $s.lastCpu = $cpu
        $s.ram = '{0:n1}' -f ($game.WorkingSet64 / 1GB)
    } elseif ($s.seen -or ((Get-Date) - $s.born).TotalMinutes -gt 3) { $f.Close(); return }
    if ($pc) { try { $s.cpuPc = '{0:n0}' -f $pc.NextValue() } catch { } }
    if ($s.tick % 5 -eq 1) {
        Read-NewLog
        try { $q = (& nvidia-smi --query-gpu=utilization.gpu,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits 2>$null) -split ',\s*'; if ($q.Count -ge 4) { $s.gpuUtil = $q[0]; $s.gpuMem = ('{0:n1}/{1:n1}' -f ([double]$q[1] / 1024), ([double]$q[2] / 1024)); $s.gpuTemp = $q[3] } } catch { }
        try { $os = Get-CimInstance Win32_OperatingSystem; $s.free = ('{0:n1}/{1:n0}' -f ($os.FreePhysicalMemory / 1MB), ($os.TotalVisibleMemorySize / 1MB)); $s.commit = '{0:n1}' -f ($os.FreeVirtualMemory / 1MB) } catch { }
    }
    $state = if (-not $game) { 'STARTING' } elseif ([int]($s.draws -as [int]) -ge 1000) { 'IN GAME' } else { 'LOADING / MENU' }
    # The test ends 60 s (settle) + $Seconds after the 3D scene first appears; the scene is taken as the first second with 1000+ draws.
    if ($state -eq 'IN GAME' -and -not $s.sceneAt) { $s.sceneAt = Get-Date }
    $timer = if ($Seconds -le 0) { '' } elseif ($s.sceneAt) {
        $left = [int](60 + $Seconds - ((Get-Date) - $s.sceneAt).TotalSeconds)
        if ($left -gt 0) { 'TIME LEFT {0}:{1:d2} of {2}:{3:d2}' -f [int][math]::Floor($left / 60), ($left % 60), [int][math]::Floor((60 + $Seconds) / 60), ((60 + $Seconds) % 60) } else { 'FINISHING' }
    } else { 'TIME LEFT about {0}:{1:d2} once loaded (elapsed {2:n0} s)' -f [int][math]::Floor((60 + $Seconds) / 60), ((60 + $Seconds) % 60), ((Get-Date) - $s.born).TotalSeconds }
    $l.Text = @"
$Who
run: $Label   [$state]   $timer
$Info   build: $Build

FPS $($s.fps)   FRAME $($s.ms) MS   SLOWEST (30 S) $('{0:n1}' -f $s.worst)   DRAWS $($s.draws)
PREPARING $($s.prep) MS:  COPIES $($s.copies) MS / $($s.copyMB) MB   TEXTURES $($s.tex) MS   ON GPU $($s.onGpu)
DRAWS DROPPED $($s.dropped)   PIPELINES BEING MADE $($s.making)
GPU BUSY $($s.gpuUtil)%   VRAM $($s.gpuMem) GB   GAME'S SHARE $($s.vramUse)/$($s.vramBudget) MB   $($s.gpuTemp) C
CPU GAME $($s.cpuGame)%   PC $($s.cpuPc)%   GAME RAM $($s.ram) GB
FREE RAM $($s.free) GB   COMMIT LEFT $($s.commit) GB
MEMORY QUERIES/FRAME $($s.ask)   GUARD FAULTS $($s.faults)   STALE RANGES $($s.stale)
$($s.phase)
ON: $setShort
THIS PANEL $('{0:n0}' -f $s.cost) MS A SECOND (reads only; never draws in the game)
"@
    try {
        if ($abSeconds -gt 0 -and -not $abNoop) {
            $idx = 0; $left = ''
            if ($s.abAt) {
                $since = ([DateTime]::UtcNow - $s.abAt).TotalSeconds
                $idx = $s.abPhase + 1 + [int][math]::Floor($since / $abSeconds)
                $left = '   next change in {0:n0} s' -f ($abSeconds - ($since % $abSeconds))
            }
            $bits = $idx % (1 -shl $abSwitches.Count)
            $on = @(); for ($k = 0; $k -lt $abSwitches.Count; $k++) { if (($bits -shr $k) -band 1) { $on += ($abSwitches[$k] -replace '^VICTORY_', '') } }
            if ($bits -eq 0) { $ab.Text = 'A   baseline (switch off)' + $left; $ab.ForeColor = [Drawing.Color]::FromArgb(110, 180, 255) }
            else { $ab.Text = 'B   ' + ($on -join ' + ') + ' ON' + $left; $ab.ForeColor = [Drawing.Color]::FromArgb(255, 170, 60) }
        }
        elseif ($Label -match '(^|-)off\d*(-|$)') { $ab.Text = 'A   this whole run is the baseline'; $ab.ForeColor = [Drawing.Color]::FromArgb(110, 180, 255) }
        elseif ($Label -match '(^|-)on\d*(-|$)') { $ab.Text = 'B   this whole run has the change on'; $ab.ForeColor = [Drawing.Color]::FromArgb(255, 170, 60) }
        else { $ab.Text = '-   not an A/B comparison'; $ab.ForeColor = [Drawing.Color]::Gray }
    } catch { $ab.Text = '' }
    $s.cost = $sw.Elapsed.TotalMilliseconds
})
$t.Start()
[Windows.Forms.Application]::Run($f)
