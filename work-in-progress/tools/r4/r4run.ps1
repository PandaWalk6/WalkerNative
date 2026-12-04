# r4run.ps1 <label> <seconds> <set file> <build> <saves> <profile> (engineer R4, card memory by section; R3's r3run.ps1 plus
# the samplers). ONE background waiter per run:
#   - starts r3\cpusample.py <label> hidden (it waits for bench-<label>\game.pid itself, then samples once a second);
#   - a commit sample the moment the run's game.pid appears ("BEFORE <label> (at its start)");
#   - the queue's run.ps1 (waits for its turn);
#   - a commit sample the moment run.ps1 returns ("right after my run <label>").
# Commit lines go to fault-sites\commit-samples.txt with the prefix "R4". Reads only, apart from that file.
param([string]$L, [int]$S, [string]$SetFile, [string]$B, [string]$Sv, [string]$P)
$env:NO_COLOR = '1'
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$bench = 'E:\crash\victory-scarlett-5080-runs\bench-' + $L
$V = (Get-Content $SetFile -Raw).Trim()
$sample = {
    param([string]$Note)
    $m = Get-CimInstance Win32_PerfRawData_PerfOS_Memory
    $os = Get-CimInstance Win32_OperatingSystem
    $gb = { param($b) [math]::Round($b / 1GB, 1) }
    $used = [double]$m.CommittedBytes
    $limit = [double]$m.CommitLimit
    $priv = (Get-Process | Measure-Object -Property PrivateMemorySize64 -Sum).Sum
    $game = Get-Process victory -ErrorAction SilentlyContinue
    $gameText = if ($game) { 'game running, private ' + (& $gb ($game | Measure-Object -Property PrivateMemorySize64 -Sum).Sum) + ' GB' } else { 'no game' }
    $line = '{0} {1}: commit used {2} of {3} GB (left {4}); all processes private {5} GB; not owned by a process {6} GB; paged pool {7}, nonpaged pool {8} GB; free RAM {9} GB; {10}' -f `
        (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), ('R4 ' + $Note), (& $gb $used), (& $gb $limit), (& $gb ($limit - $used)), (& $gb $priv), (& $gb ($used - $priv)), `
        (& $gb ([double]$m.PoolPagedBytes)), (& $gb ([double]$m.PoolNonpagedBytes)), (& $gb ([double]$os.FreePhysicalMemory * 1KB)), $gameText
    Add-Content -Path 'E:\crash\victory-scarlett-5080-runs\fault-sites\commit-samples.txt' -Value $line
    $line
}
Start-Process python -WindowStyle Hidden -ArgumentList @((Join-Path $tools 'r3\cpusample.py'), $L) | Out-Null
# (from pair 3 on) TH2's light sampler of the other processes beside the run: tools\th\machine-<label>.txt
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $tools 'th\machine.ps1'), '-Label', $L, '-Every', '30') | Out-Null
$atStart = Start-Job -ArgumentList $bench, $L, $sample.ToString() -ScriptBlock {
    param($bench, $L, $code)
    $pidf = Join-Path $bench 'game.pid'
    while (-not (Test-Path $pidf)) { Start-Sleep -Milliseconds 500 }
    & ([scriptblock]::Create($code)) ('BEFORE ' + $L + ' (at its start)')
}
& powershell -File (Join-Path $tools 'run.ps1') $L $S $V -Build $B -Saves $Sv -ConsoleProfile $P -Who "CARD MEMORY BY SECTION - engineer R4"
& $sample ('right after my run ' + $L)
Wait-Job $atStart -Timeout 5 | Out-Null
Receive-Job $atStart
Remove-Job $atStart -Force
