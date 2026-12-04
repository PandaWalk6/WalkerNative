# (Engineer TH2) What else runs on the machine beside a bench run: every -Every seconds while the run's game lives,
# the processor time each process used since the last sample (Get-Process TotalProcessorTime), the top -Top by that,
# the machine's busy logical processors (Win32_PerfFormattedData_PerfOS_Processor _Total), and the build locks live
# then. Light (a few calls a minute); not a heavy job. Output: tools\th\machine-<label>.txt
#   powershell -File machine.ps1 -Label <label> [-Every 60] [-Top 12]
param([string]$Label, [int]$Every = 60, [int]$Top = 12)
$dir = "E:\crash\victory-scarlett-5080-runs\bench-$Label"
$out = "E:\crash\victory-scarlett-5080-runs\fault-sites\tools\th\machine-$Label.txt"
while (-not (Test-Path "$dir\game.pid")) { Start-Sleep 5 }
$gamePid = [int](Get-Content "$dir\game.pid" -TotalCount 1)
"machine beside $Label (game pid $gamePid), every $Every s; processor-ms a second per process since the last sample" | Out-File $out -Encoding utf8
$last = @{}
$lastT = Get-Date
foreach ($p in Get-Process) { try { $last[$p.Id] = $p.TotalProcessorTime.TotalMilliseconds } catch {} }
while (Get-Process -Id $gamePid -ErrorAction SilentlyContinue) {
    Start-Sleep $Every
    $now = Get-Date
    $secs = ($now - $lastT).TotalSeconds
    $rows = @()
    $all = 0.0
    foreach ($p in Get-Process) {
        try { $t = $p.TotalProcessorTime.TotalMilliseconds } catch { continue }
        $d = if ($last.ContainsKey($p.Id)) { $t - $last[$p.Id] } else { 0 }
        $last[$p.Id] = $t
        if ($d -gt 0) { $all += $d; $rows += [pscustomobject]@{ Name = $p.ProcessName; Id = $p.Id; Ms = $d / $secs } }
    }
    $lastT = $now
    $busy = try { (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime * 16 / 100 } catch { -1 }
    $locks = @(Get-ChildItem 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\build-locks' -Filter '*.lock' -ErrorAction SilentlyContinue | Where-Object { ((Get-Date) - $_.LastWriteTime).TotalSeconds -lt 180 } | ForEach-Object { $_.Name })
    $game = ($rows | Where-Object { $_.Id -eq $gamePid } | Measure-Object Ms -Sum).Sum
    "{0:HH:mm:ss} all processes {1:N0} processor-ms a second ({2:N1} processors); game {3:N0} ({4:N1}); outside the game {5:N0} ({6:N1}); busy now (perf counter) {7:N1} of 16; build locks: {8}" -f $now, ($all / $secs), ($all / $secs / 1000), $game, ($game / 1000), ($all / $secs - $game), (($all / $secs - $game) / 1000), $busy, ($(if ($locks.Count) { $locks -join ',' } else { 'none' })) | Out-File $out -Append -Encoding utf8
    $rows | Sort-Object Ms -Descending | Select-Object -First $Top | ForEach-Object { "    {0,-28} {1,7} {2,8:N0}" -f $_.Name, $_.Id, $_.Ms } | Out-File $out -Append -Encoding utf8
}
"game gone {0:HH:mm:ss}" -f (Get-Date) | Out-File $out -Append -Encoding utf8
