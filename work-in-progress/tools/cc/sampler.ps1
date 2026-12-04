# (Engineer CC, a copy of engineer I2's) powershell -File sampler.ps1 [-Until HH:mm] : every 10 s, which bench run is in the game; at the start of
# each int-* run (its bench folder appears) one commit line into fault-sites\commit-samples.txt; while an int-* run is
# in the game, every compiler / linker / python beside it into sampler.log (one line a sample that has any).
param([string]$Until = '07:00')
$root = 'E:\crash\victory-scarlett-5080-runs'
$log = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'sampler-cc.log'
$samples = "$root\fault-sites\commit-samples.txt"
$end = [datetime]::ParseExact($Until, 'HH:mm', $null); if ($end -lt (Get-Date)) { $end = $end.AddDays(1) }
$seen = @{}
foreach ($d in Get-ChildItem $root -Directory -Filter 'bench-*') { $seen[$d.Name] = $true }
function Get-Commit([string]$what) {
    $m = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory
    $p = (Get-Process | Measure-Object PrivateMemorySize64 -Sum).Sum
    $g = Get-Process victory -ErrorAction SilentlyContinue | Select-Object -First 1
    $gs = if ($g) { 'game running, private {0:N1} GB' -f ($g.PrivateMemorySize64 / 1GB) } else { 'no game yet' }
    '{0} {1}: commit used {2:N1} of {3:N1} GB (left {4:N1}); all processes private {5:N1} GB; not owned by a process {6:N1} GB; paged pool {7:N1}, nonpaged pool {8:N1} GB; {9} (engineer CC sampler)' -f `
        (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $what, ($m.CommittedBytes / 1GB), ($m.CommitLimit / 1GB), (($m.CommitLimit - $m.CommittedBytes) / 1GB), ($p / 1GB), (($m.CommittedBytes - $p) / 1GB), ($m.PoolPagedBytes / 1GB), ($m.PoolNonpagedBytes / 1GB), $gs
}
$current = $null
while ((Get-Date) -lt $end) {
    foreach ($d in Get-ChildItem $root -Directory -Filter 'bench-*') {
        if (-not $seen.ContainsKey($d.Name)) {
            $seen[$d.Name] = $true
            $label = $d.Name.Substring(6)
            if ($label.StartsWith('cc-')) { Add-Content $samples (Get-Commit "at the start of $label") }
            $current = $label
        }
    }
    if ($current -and (Test-Path "$root\bench-$current\result.json")) { $current = $null }
    if ($current -and $current.StartsWith('cc-') -and (Get-Process victory -ErrorAction SilentlyContinue)) {
        $beside = @(Get-Process -Name rustc, cargo, cl, link, 'lld-link', clang, python, python3, ghidra, java -ErrorAction SilentlyContinue)
        if ($beside.Count) {
            $cpu = ($beside | ForEach-Object { '{0}#{1} cpu {2:N0}s' -f $_.Name, $_.Id, $_.CPU }) -join ', '
            Add-Content $log ('{0} {1}: beside the game: {2}' -f (Get-Date -Format 'HH:mm:ss'), $current, $cpu)
        }
    }
    Start-Sleep 10
}
