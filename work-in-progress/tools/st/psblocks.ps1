# psblocks.ps1 (ST1): the script blocks (event 4104) PowerShell ran between two times, process by process, first
# characters of each (read-only: the Microsoft-Windows-PowerShell/Operational event log).
param([datetime]$From = '2026-12-03 21:20', [datetime]$To = '2026-12-03 21:25', [int]$Chars = 400)
$x = Get-WinEvent -FilterHashtable @{LogName = 'Microsoft-Windows-PowerShell/Operational'; StartTime = $From; EndTime = $To; Id = 4104 } -ErrorAction SilentlyContinue
foreach ($e in ($x | Sort-Object TimeCreated)) {
    $m = [string]$e.Message
    $i = $m.IndexOf('Creating Scriptblock text')
    $body = if ($i -ge 0) { $m.Substring($i) } else { $m }
    $body = ($body -replace '\s+', ' ')
    if ($body.Length -gt $Chars) { $body = $body.Substring(0, $Chars) }
    '{0:HH:mm:ss.fff} pid {1}: {2}' -f $e.TimeCreated, $e.ProcessId, $body
}
