# pslog.ps1 (ST1): which PowerShell processes ran between two times, and what script each ran (read-only: the
# Microsoft-Windows-PowerShell/Operational event log). For each process: first and last event, event counts, and the
# first script path or command named in its events.
param([datetime]$From = '2026-12-03 21:12', [datetime]$To = '2026-12-03 21:26')
$x = Get-WinEvent -FilterHashtable @{LogName = 'Microsoft-Windows-PowerShell/Operational'; StartTime = $From; EndTime = $To } -ErrorAction SilentlyContinue
foreach ($g in ($x | Group-Object ProcessId)) {
    $evs = $g.Group | Sort-Object TimeCreated
    $what = ''
    foreach ($e in $evs) {
        $m = [string]$e.Message
        $hit = [regex]::Match($m, '[A-Za-z]:[\\/][^\s"'']*?\.ps1')
        if ($hit.Success) { $what = $hit.Value; break }
        $hit = [regex]::Match($m, 'Host Application = ([^\r\n]*)')
        if ($hit.Success -and -not $what) { $what = $hit.Groups[1].Value }
    }
    if ($what.Length -gt 150) { $what = $what.Substring(0, 150) }
    $ids = ($evs | Group-Object Id | ForEach-Object { "$($_.Name)x$($_.Count)" }) -join ' '
    '{0,6} {1:HH:mm:ss}-{2:HH:mm:ss} {3,-28} {4}' -f $g.Name, $evs[0].TimeCreated, $evs[-1].TimeCreated, $ids, $what
}
