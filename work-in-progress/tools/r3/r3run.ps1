# r3run.ps1 <label> <seconds> <set> <build> <saves> <profile> : the queue's run, then a commit sample the moment it ends.
param([string]$L, [int]$S, [string]$V, [string]$B, [string]$Sv, [string]$P)
$env:NO_COLOR = '1'
& powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 $L $S $V -Build $B -Saves $Sv -ConsoleProfile $P -Who "CARD MEMORY BY SECTION - engineer R3"
& powershell -NoProfile -File (Join-Path $PSScriptRoot "commit.ps1") ("right after my run " + $L)
