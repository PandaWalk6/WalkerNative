# commit.ps1 "<note>" : one system-commit sample, appended to fault-sites\commit-samples.txt (engineer R3)
param([string]$Note = '')
$m = Get-CimInstance Win32_PerfRawData_PerfOS_Memory
$os = Get-CimInstance Win32_OperatingSystem
$gb = { param($b) [math]::Round($b / 1GB, 1) }
$used = [double]$m.CommittedBytes
$limit = [double]$m.CommitLimit
$priv = (Get-Process | Measure-Object -Property PrivateMemorySize64 -Sum).Sum
$game = Get-Process victory -ErrorAction SilentlyContinue
$gameText = if ($game) { 'game running, private ' + (& $gb ($game | Measure-Object -Property PrivateMemorySize64 -Sum).Sum) + ' GB' } else { 'no game' }
$line = '{0} {1}: commit used {2} of {3} GB (left {4}); all processes private {5} GB; not owned by a process {6} GB; paged pool {7}, nonpaged pool {8} GB; free RAM {9} GB; {10}' -f `
    (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), ('R3 ' + $Note), (& $gb $used), (& $gb $limit), (& $gb ($limit - $used)), (& $gb $priv), (& $gb ($used - $priv)), `
    (& $gb ([double]$m.PoolPagedBytes)), (& $gb ([double]$m.PoolNonpagedBytes)), (& $gb ([double]$os.FreePhysicalMemory * 1KB)), $gameText
Add-Content -Path 'E:\crash\victory-scarlett-5080-runs\fault-sites\commit-samples.txt' -Value $line
Write-Host $line
