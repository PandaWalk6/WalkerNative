# uprun.ps1 <label> <seconds> <set file> <build> <saves> [profile] (engineer U1, upload hooks). One run through the
# queue's run.ps1 (it waits for its turn). Reads only; writes nothing but what run.ps1 writes.
param([string]$L, [int]$S, [string]$SetFile, [string]$B, [string]$Sv, [string]$P = 'series-s')
$env:NO_COLOR = '1'
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$V = (Get-Content $SetFile -Raw).Trim()
& powershell -File (Join-Path $tools 'run.ps1') $L $S $V -Build $B -Saves $Sv -ConsoleProfile $P -Who "UPLOAD HOOKS - engineer U1"
