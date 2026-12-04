# live-chart.ps1 (lead, 2026-12-03; the owner asked for a chart that is live while the game runs, with vertical
# lines where an A/B switch flips). A window that follows the test in the game:
#   top:    frames shown in each second (dashed line: 30 fps)
#   bottom: every frame's time in ms (dashed line: 33.3 ms; clipped at the top of the scale)
#   a vertical line at every A/B switch (VICTORY_AB), the stretches with the switch ON shaded and named,
#   and the running score: typical frame time with the switch ON against OFF.
# (PowerShell does not tell $r from $R or $x from $X: the names in Draw-Chart are kept apart on purpose.)
# It only READS: the frame file the game writes as it goes (frame-meter\native-present-<pid>-*.csv) and the test's
# log (for the "A/B phase" lines). It starts, stops and changes nothing, and runs at low priority.
#   powershell -File live-chart.ps1                 the window (follows whatever test is in the game)
#   powershell -File live-chart.ps1 -Window 180     seconds shown (default 120)
#   powershell -File live-chart.ps1 -Snapshot x.png draw once into a picture and exit
param([int]$Window = 120, [string]$Snapshot = '')

$tools = $PSScriptRoot
$root = Split-Path -Parent (Split-Path -Parent $tools)
$meter = Join-Path $root 'frame-meter'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
try { (Get-Process -Id $PID).PriorityClass = 'BelowNormal' } catch { }

$script:run = $null      # what is being followed
function New-Run($csv) {
    $name = [IO.Path]::GetFileNameWithoutExtension($csv.Name)          # native-present-<pid>-<ns since 1970>
    $parts = $name -split '-'
    $gamePid = [int]$parts[2]
    $label = ''; $log = ''
    foreach ($d in @(Get-ChildItem $root -Directory -Filter 'bench-*' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 8)) {
        $pf = Join-Path $d.FullName 'game.pid'
        if ((Test-Path $pf) -and ((Get-Content $pf -TotalCount 1).Trim() -eq [string]$gamePid)) { $label = $d.Name.Substring(6); $log = Join-Path $d.FullName 'stderr.log'; break }
    }
    $note = ''
    $nf = Join-Path $tools 'job-notes.txt'
    if ($label -and (Test-Path $nf)) {
        $best = -1
        foreach ($line in @(Get-Content $nf)) {
            $p = $line.Trim() -split ';', 2
            if ($p.Count -lt 2 -or $p[0].StartsWith('#')) { continue }
            $pat = $p[0].Trim()
            if ($pat -eq $label) { $note = $p[1].Trim(); break }
            if ($pat.EndsWith('*') -and $label.StartsWith($pat.TrimEnd('*')) -and $pat.Length -gt $best) { $note = $p[1].Trim(); $best = $pat.Length }
        }
    }
    [pscustomobject]@{
        Csv = $csv.FullName; Pid = $gamePid; Label = $label; Log = $log; Note = $note
        Start = [double]$parts[3] / 1e9                                    # the first present, seconds since 1970
        CsvPos = [long]0; CsvRest = ''; LogPos = [long]0; LogRest = ''
        Q0 = [long]-1; Freq = [double]10000000; LastT = [double]-1
        T = New-Object 'System.Collections.Generic.List[double]'          # each frame's end, seconds since the first present
        Ms = New-Object 'System.Collections.Generic.List[double]'
        Marks = New-Object 'System.Collections.Generic.List[object]'      # A/B phase ends: T, On (of the phase that ended), Names
        Switch = ''; On = New-Object 'System.Collections.Generic.List[double]'; Off = New-Object 'System.Collections.Generic.List[double]'
        Alive = $true
    }
}

function Read-New([string]$path, [long]$pos, [string]$rest) {
    # What was added to a file that is still being written: (new position, new carry, complete lines).
    try {
        $fs = New-Object IO.FileStream($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    } catch { return @($pos, $rest, @()) }
    try {
        if ($fs.Length -le $pos) { return @($pos, $rest, @()) }
        [void]$fs.Seek($pos, 'Begin')
        $buf = New-Object byte[] ([Math]::Min($fs.Length - $pos, 64MB))
        $n = $fs.Read($buf, 0, $buf.Length)
        $text = $rest + [Text.Encoding]::UTF8.GetString($buf, 0, $n)
        $cut = $text.LastIndexOf("`n")
        if ($cut -lt 0) { return @(($pos + $n), $text, @()) }
        return @(($pos + $n), $text.Substring($cut + 1), ($text.Substring(0, $cut) -split "`n"))
    } finally { $fs.Dispose() }
}

$rxPhase = [regex]'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z\s.*A/B phase (\d+) bits (\d+) on \[([^\]]*)\]'
$epoch = [datetime]::new(1970, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)

function Update-Run {
    # Follow the newest frame file that is being written (or was, a moment ago).
    $script:look = 1 + [int]$script:look
    $newest = $null
    if (-not $script:run -or -not $script:run.Alive -or $script:look % 10 -eq 0) {
        $since = (Get-Date).AddMinutes(-30)
        $newest = Get-ChildItem $meter -Filter 'native-present-*.csv' -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -gt $since -or $_.CreationTime -gt $since } | Sort-Object CreationTime -Descending | Select-Object -First 1
    }
    if ($newest -and (-not $script:run -or $script:run.Csv -ne $newest.FullName)) {
        $gamePid = [int](([IO.Path]::GetFileNameWithoutExtension($newest.Name) -split '-')[2])
        if ((Get-Process -Id $gamePid -ErrorAction SilentlyContinue) -or -not $script:run) { $script:run = New-Run $newest }
    }
    $r = $script:run
    if (-not $r) { return }
    $r.Alive = [bool](Get-Process -Id $r.Pid -ErrorAction SilentlyContinue)
    if (-not $r.Label) {                                                    # the test folder may come a moment after the file
        $again = New-Run (Get-Item $r.Csv)
        if ($again.Label) { $r.Label = $again.Label; $r.Log = $again.Log; $r.Note = $again.Note }
    }
    $got = Read-New $r.Csv $r.CsvPos $r.CsvRest
    $r.CsvPos = $got[0]; $r.CsvRest = $got[1]
    foreach ($line in $got[2]) {
        $c = $line.Split(',')
        if ($c.Count -lt 6 -or $c[0] -eq 'ProcessID') { continue }
        $q = [long]0; if (-not [long]::TryParse($c[4], [ref]$q)) { continue }
        if ($r.Q0 -lt 0) { $r.Q0 = $q; $f = [double]0; if ([double]::TryParse($c[5], [ref]$f) -and $f -gt 0) { $r.Freq = $f } }
        $t = ($q - $r.Q0) / $r.Freq
        if ($r.LastT -ge 0) { $r.T.Add($t); $r.Ms.Add(($t - $r.LastT) * 1000.0) }
        $r.LastT = $t
    }
    if ($r.Log -and (Test-Path $r.Log)) {
        $got = Read-New $r.Log $r.LogPos $r.LogRest
        $r.LogPos = $got[0]; $r.LogRest = $got[1]
        foreach ($line in $got[2]) {
            if ($line.IndexOf('A/B phase') -lt 0) { continue }
            $m = $rxPhase.Match($line)
            if (-not $m.Success) { continue }
            $when = [datetime]::ParseExact($m.Groups[1].Value.Substring(0, 23), 'yyyy-MM-ddTHH:mm:ss.fff', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal)
            $t = ($when - $epoch).TotalSeconds - $r.Start
            $names = $m.Groups[4].Value.Trim()
            $on = $names.Length -gt 0
            if ($on -and -not $r.Switch) { $r.Switch = $names }
            # The phase that just ended: its frames (the first 3 s left out, as abstab.py does) go to its side.
            $from = if ($r.Marks.Count) { $r.Marks[$r.Marks.Count - 1].T } else { $t - 10 }
            $vals = New-Object 'System.Collections.Generic.List[double]'
            for ($i = $r.T.Count - 1; $i -ge 0 -and $r.T[$i] -gt $from + 3; $i--) { if ($r.T[$i] -le $t) { $vals.Add($r.Ms[$i]) } }
            if ($vals.Count -ge 20) { $vals.Sort(); $med = $vals[[int]($vals.Count / 2)]; if ($on) { $r.On.Add($med) } else { $r.Off.Add($med) } }
            $r.Marks.Add([pscustomobject]@{ T = $t; On = $on; Names = $names })
        }
    }
}

# The loops over every frame are compiled: as PowerShell loops they took two thirds of a processor core, on a PC the
# game already fills. With them compiled the window is a few percent of one core.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System; using System.Collections.Generic; using System.Drawing;
public static class LiveMath {
    public static double[] Recent(List<double> t, List<double> ms, double from) {
        var v = new List<double>();
        for (int i = t.Count - 1; i >= 0 && t[i] > from; i--) v.Add(ms[i]);
        v.Sort(); return v.ToArray();
    }
    public static PointF[] FramePoints(List<double> t, List<double> ms, double x0, double window, float xl, float xr, float top, float bottom, double cap) {
        int first = t.Count - 1; while (first > 0 && t[first - 1] >= x0) first--;
        if (first < 0) return new PointF[0];
        var pts = new PointF[t.Count - first];
        for (int i = first; i < t.Count; i++)
            pts[i - first] = new PointF((float)(xl + (xr - xl) * (t[i] - x0) / window), (float)(bottom - (bottom - top) * Math.Min(ms[i], cap) / cap));
        return pts;
    }
    public static PointF[] FpsPoints(List<double> t, double x0, double now, double window, float xl, float xr, float top, float bottom, double ymax) {
        int s0 = (int)Math.Ceiling(x0), s1 = (int)Math.Floor(now);
        if (s1 <= s0) return new PointF[0];
        var counts = new int[s1 - s0];
        for (int i = t.Count - 1; i >= 0 && t[i] >= s0; i--) { int s = (int)Math.Floor(t[i]) - s0; if (s >= 0 && s < counts.Length) counts[s]++; }
        var pts = new PointF[counts.Length];
        for (int k = 0; k < counts.Length; k++)
            pts[k] = new PointF((float)(xl + (xr - xl) * (s0 + k + 0.5 - x0) / window), (float)(bottom - (bottom - top) * Math.Min((double)counts[k], ymax) / ymax));
        return pts;
    }
}
"@

function Get-Median($list) { if ($list.Count -eq 0) { return [double]::NaN }; $a = $list.ToArray(); [Array]::Sort($a); $a[[int]($a.Length / 2)] }

$cBlue = [Drawing.Color]::FromArgb(0x25, 0x7d, 0xe0); $cText = [Drawing.Color]::FromArgb(0x19, 0x19, 0x19); $cText2 = [Drawing.Color]::FromArgb(0x66, 0x66, 0x66)
$cGrid = [Drawing.Color]::FromArgb(0xe8, 0xe8, 0xe8); $cRef = [Drawing.Color]::FromArgb(0x9c, 0x9c, 0x9c); $cBand = [Drawing.Color]::FromArgb(0xea, 0xf2, 0xfd)
$cSwitch = [Drawing.Color]::FromArgb(0x55, 0x55, 0x55)
$fTitle = New-Object Drawing.Font('Segoe UI', 13, [Drawing.FontStyle]::Bold); $fText = New-Object Drawing.Font('Segoe UI', 10); $fSmall = New-Object Drawing.Font('Segoe UI', 9)
$fBig = New-Object Drawing.Font('Segoe UI', 20, [Drawing.FontStyle]::Bold); $fBold = New-Object Drawing.Font('Segoe UI', 10, [Drawing.FontStyle]::Bold)

function Draw-Chart([int]$w, [int]$h) {
    $bmp = New-Object Drawing.Bitmap($w, $h)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'ClearTypeGridFit'
    $g.Clear([Drawing.Color]::White)
    $bText = New-Object Drawing.SolidBrush($cText); $bText2 = New-Object Drawing.SolidBrush($cText2); $bBand = New-Object Drawing.SolidBrush($cBand)
    $pGrid = New-Object Drawing.Pen($cGrid, 1); $pRef = New-Object Drawing.Pen($cRef, 1.5); $pRef.DashPattern = @(6, 5)
    $pLine = New-Object Drawing.Pen($cBlue, 2); $pLine.LineJoin = 'Round'; $pThin = New-Object Drawing.Pen($cBlue, 1.2)
    $pSwitch = New-Object Drawing.Pen($cSwitch, 1.5)
    $run = $script:run
    if (-not $run -or $run.T.Count -lt 2) {
        $g.DrawString('Waiting for a test to start (this window follows whatever test is in the game).', $fText, $bText2, 20, 20)
        $g.Dispose(); return $bmp
    }
    $now = $run.T[$run.T.Count - 1]
    $x0 = [Math]::Max(0.0, $now - $Window); $x1 = $x0 + $Window
    $xl = 62; $xr = $w - 150; $top1 = 96; $bot1 = [int]($h * 0.50); $top2 = $bot1 + 44; $bot2 = $h - 40
    $fx = { param($t) $xl + ($xr - $xl) * ($t - $x0) / $Window }
    # --- heading and the numbers now
    $state = if ($run.Alive) { 'LIVE' } else { 'ended' }
    $g.DrawString(("{0}  [{1}]" -f $(if ($run.Label) { $run.Label } else { "game process $($run.Pid)" }), $state), $fTitle, $bText, $xl - 44, 8)
    if ($run.Note) { $g.DrawString($run.Note, $fText, $bText2, $xl - 44, 34) }
    $recent = [LiveMath]::Recent($run.T, $run.Ms, $now - 5)                     # sorted
    $fpsNow = $recent.Length / 5.0
    $g.DrawString(('{0:n0} fps' -f $fpsNow), $fBig, $bText, $xr - 4, 2)
    $g.DrawString(('typical {0:n0} ms' -f $(if ($recent.Length) { $recent[[int]($recent.Length / 2)] } else { 0 })), $fText, $bText2, $xr, 40)
    if ($run.Marks.Count) {
        $last = $run.Marks[$run.Marks.Count - 1]
        $nowOn = -not $last.On                                              # one switch: the sides take turns
        $sw = if ($run.Switch) { $run.Switch -replace '^VICTORY_', '' } else { 'switch' }
        $g.DrawString(("A/B: {0} is {1} now" -f $sw, $(if ($nowOn) { 'ON' } else { 'OFF' })), $fBold, $bText, $xl - 44, 58)
        $mOn = Get-Median $run.On; $mOff = Get-Median $run.Off
        $score = "typical frame so far:  ON {0:n1} ms ({1} stretches)   OFF {2:n1} ms ({3} stretches)" -f $mOn, $run.On.Count, $mOff, $run.Off.Count
        $g.DrawString($score, $fText, $bText, $xl + 250, 58)
    }
    # --- shaded ON stretches and a line at every switch (both panels)
    foreach ($pair in @(@($top1, $bot1), @($top2, $bot2))) {
        $prev = $null
        foreach ($m in $run.Marks) {
            $a = if ($prev) { $prev.T } else { $m.T - 10 }
            if ($m.On -and $m.T -gt $x0 -and $a -lt $x1) {
                $xa = [Math]::Max((& $fx $a), $xl); $xb = [Math]::Min((& $fx $m.T), $xr)
                if ($xb -gt $xa) { $g.FillRectangle($bBand, [float]$xa, [float]$pair[0], [float]($xb - $xa), [float]($pair[1] - $pair[0])) }
            }
            $prev = $m
        }
        if ($prev -and -not $prev.On -and $prev.T -lt $x1) {                # the stretch running now, if it is the ON one
            $xa = [Math]::Max((& $fx $prev.T), $xl); $xb = [Math]::Min((& $fx $now), $xr)
            if ($xb -gt $xa) { $g.FillRectangle($bBand, [float]$xa, [float]$pair[0], [float]($xb - $xa), [float]($pair[1] - $pair[0])) }
        }
    }
    # --- panel 1: frames each second
    $g.DrawString('Frames shown each second (fps)', $fBold, $bText, $xl, $top1 - 20)
    $Y1 = { param($v) $bot1 - ($bot1 - $top1) * [Math]::Min($v, 40) / 40.0 }
    foreach ($tick in 0, 10, 20, 30, 40) { $y = & $Y1 $tick; $g.DrawLine($pGrid, [float]$xl, [float]$y, [float]$xr, [float]$y); $g.DrawString([string]$tick, $fSmall, $bText2, $xl - 26, $y - 8) }
    $y30 = & $Y1 30; $g.DrawLine($pRef, [float]$xl, [float]$y30, [float]$xr, [float]$y30); $g.DrawString('30 fps', $fSmall, $bText2, $xr + 6, $y30 - 8)
    $pts = [LiveMath]::FpsPoints($run.T, $x0, $now, $Window, $xl, $xr, $top1, $bot1, 40)
    if ($pts.Length -gt 1) { $g.DrawLines($pLine, $pts) }
    # --- panel 2: every frame's time
    $cap = 150.0
    $g.DrawString('Time of every frame (ms) - spikes are stutter', $fBold, $bText, $xl, $top2 - 20)
    $Y2 = { param($v) $bot2 - ($bot2 - $top2) * [Math]::Min($v, $cap) / $cap }
    foreach ($tick in 0, 50, 100, 150) { $y = & $Y2 $tick; $g.DrawLine($pGrid, [float]$xl, [float]$y, [float]$xr, [float]$y); $g.DrawString([string]$tick, $fSmall, $bText2, $xl - 30, $y - 8) }
    $y33 = & $Y2 33.3; $g.DrawLine($pRef, [float]$xl, [float]$y33, [float]$xr, [float]$y33); $g.DrawString('33.3 ms', $fSmall, $bText2, $xr + 6, $y33 - 8)
    $pts = [LiveMath]::FramePoints($run.T, $run.Ms, $x0, $Window, $xl, $xr, $top2, $bot2, $cap)
    if ($pts.Length -gt 1) { $g.SmoothingMode = 'None'; $g.DrawLines($pThin, $pts); $g.SmoothingMode = 'AntiAlias' }   # thousands of segments: plain lines are far cheaper
    # --- the switch lines, named, over both panels; the time axis
    foreach ($m in $run.Marks) {
        if ($m.T -lt $x0 -or $m.T -gt $x1) { continue }
        $px = & $fx $m.T
        $g.DrawLine($pSwitch, [float]$px, [float]($top1 - 2), [float]$px, [float]$bot1)
        $g.DrawLine($pSwitch, [float]$px, [float]($top2 - 2), [float]$px, [float]$bot2)
        $g.DrawString($(if ($m.On) { 'off' } else { 'ON' }), $fSmall, $bText, [float]($px + 2), [float]($top1 + 1))   # what begins at this line
    }
    for ($s = [int][Math]::Ceiling($x0 / 10) * 10; $s -le $x1; $s += 10) {
        $px = & $fx $s
        $g.DrawLine($pGrid, [float]$px, [float]$bot2, [float]$px, [float]($bot2 + 5))
        if ($s % 30 -eq 0) { $g.DrawString(('{0}:{1:d2}' -f [int][Math]::Floor($s / 60), ($s % 60)), $fSmall, $bText2, [float]($px - 14), [float]($bot2 + 8)) }
    }
    $g.DrawString('min:sec since the first frame', $fSmall, $bText2, [float]($xr - 170), [float]($bot2 + 22))
    $g.Dispose()
    $bmp
}

if ($Snapshot) {
    Update-Run
    $bmp = Draw-Chart 1100 560
    $bmp.Save($Snapshot); $bmp.Dispose()
    return
}

Add-Type -Namespace LiveChart -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);'
[Windows.Forms.Application]::EnableVisualStyles()
$f = New-Object Windows.Forms.Form
$f.Text = 'Live frame chart - follows the test in the game'
$f.Size = New-Object Drawing.Size(1120, 620); $f.MinimumSize = New-Object Drawing.Size(700, 420); $f.StartPosition = 'Manual'
$f.Location = New-Object Drawing.Point(40, 40)
$box = New-Object Windows.Forms.PictureBox; $box.Dock = 'Fill'
$bar = New-Object Windows.Forms.Panel; $bar.Dock = 'Bottom'; $bar.Height = 28
$chk = New-Object Windows.Forms.CheckBox; $chk.Text = 'Keep this window on top'; $chk.AutoSize = $true; $chk.Location = New-Object Drawing.Point(10, 4)
$chk.Add_CheckedChanged({ $f.TopMost = $chk.Checked })
$bar.Controls.Add($chk)
$f.Controls.Add($box); $f.Controls.Add($bar)
$timer = New-Object Windows.Forms.Timer; $timer.Interval = 1000
$timer.Add_Tick({
    try {
        Update-Run
        $bmp = Draw-Chart ([Math]::Max(400, $box.ClientSize.Width)) ([Math]::Max(300, $box.ClientSize.Height))
        $old = $box.Image; $box.Image = $bmp; if ($old) { $old.Dispose() }
    } catch { $f.Text = 'Live frame chart - ' + $_.Exception.Message }
})
$f.Add_Shown({ [void][LiveChart.Win]::ShowWindow($f.Handle, 1); $timer.Start() })
[Windows.Forms.Application]::Run($f)
