# Live view of the Ghidra analysis of the game (the one that keeps its database). Ctrl-C stops watching, not the analysis.
$log = 'E:\crash\victory-scarlett-5080-runs\fault-sites\rea\persistent-analysis.log'
$proj = 'E:\crash\tools\ghidra\projects'
$colors = @{ 'ERROR' = 'Red'; 'WARN' = 'DarkYellow'; 'INFO' = 'Gray'; 'DEBUG' = 'DarkGray' }
$spin = '|', '/', '-', '\'
$seen = 0; $tick = 0; $byWho = @{}; $funcs = New-Object 'System.Collections.Generic.HashSet[string]'
Write-Host ''
Write-Host '  GHIDRA  is reading game_scarlett_master.exe  (115 MB, no symbols)' -ForegroundColor Cyan
Write-Host '  Each line below is Ghidra saying what it just looked at. Warnings are normal:' -ForegroundColor DarkCyan
Write-Host '  they mean "this spot only exists while the game is running", not "something broke".' -ForegroundColor DarkCyan
Write-Host ''
while ($true) {
    if (Test-Path $log) {
        $lines = @(Get-Content $log -ErrorAction SilentlyContinue)
        if ($lines.Count -gt $seen) {
            foreach ($l in $lines[$seen..($lines.Count - 1)]) {
                if (-not $l.Trim()) { continue }
                $lvl = ($l -split '\s+')[0]
                $who = if ($l -match '\(([A-Za-z0-9]+)\)\s*$') { $Matches[1] } else { 'Ghidra' }
                $byWho[$who] = 1 + [int]$byWho[$who]
                foreach ($m in [regex]::Matches($l, '\b14[0-9a-f]{7}\b')) { [void]$funcs.Add($m.Value) }
                $c = if ($colors.ContainsKey($lvl)) { $colors[$lvl] } else { 'Gray' }
                $short = if ($l.Length -gt 150) { $l.Substring(0, 150) + '...' } else { $l }
                Write-Host $short -ForegroundColor $c
            }
            $seen = $lines.Count
        }
    }
    $j = Get-Process java -ErrorAction SilentlyContinue | Sort-Object CPU -Descending | Select-Object -First 1
    $size = [math]::Round(((Get-ChildItem $proj -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum / 1GB), 2)
    $top = ($byWho.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 | ForEach-Object { "$($_.Key) $($_.Value)" }) -join ', '
    $tick++
    if ($j) {
        $mins = ((Get-Date) - $j.StartTime).TotalMinutes
        $bar = ('#' * [math]::Min(30, [int]($mins / 5))).PadRight(30, '.')
        Write-Host ("  {0} [{1}] {2:n0} of ~150 min | CPU {3:n0} min | RAM {4:n1} GB | database {5} GB | places in the game mentioned: {6:n0} | busiest: {7}" -f $spin[$tick % 4], $bar, $mins, ($j.CPU / 60), ($j.WorkingSet64 / 1GB), $size, $funcs.Count, $top) -ForegroundColor Yellow
    } else {
        $done = (Test-Path $log) -and ((Get-Content $log -Tail 30) -match 'Analysis succeeded|REPORT: Save succeeded|REPORT: Import succeeded')
        if ($done) { Write-Host ("  FINISHED - the analysis is saved in $proj ({0} GB). You can open it with ghidraRun.bat." -f $size) -ForegroundColor Green }
        else { Write-Host '  Ghidra is not running and the log shows no finish line - it was stopped before completing.' -ForegroundColor Red }
    }
    Start-Sleep 20
}
