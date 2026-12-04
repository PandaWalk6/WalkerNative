# Engineer TH: finishes a build's offline warm in pieces, each started by safe-build at the start of a non-timing test
# and small enough to end inside it (run.ps1 starts no test while a victory.exe lives). Stops when the fingerprint's
# pipelines are all made or at -Until (HH:mm).
param([string]$Build, [string]$Fingerprint, [int]$Total, [int]$Piece = 550, [string]$Until = '06:20')
$done = 'E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache\pipelines\warm-done.txt'
$stop = [datetime]::ParseExact($Until, 'HH:mm', $null)
while ((Get-Date) -lt $stop) {
    $n = @(Get-Content $done | Where-Object { $_ -like "$Fingerprint*" }).Count
    Write-Host ("warm-pieces: {0:HH:mm:ss} {1} of {2} made" -f (Get-Date), $n, $Total)
    if ($n -ge $Total) { break }
    $cmd = "powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\th\warm.ps1 -Build $Build -EnvFrom E:\crash\victory-scarlett-5080-runs\bench-lead-city-warm\env.txt -Cache E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache -Add 'VICTORY_BIND_NATIVE=1' -Jobs 10 -Limit $Piece"
    & powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Shell powershell $cmd -Who "engineer TH (warm $Build, a piece of $Piece)" -FreshSeconds 45
}
$n = @(Get-Content $done | Where-Object { $_ -like "$Fingerprint*" }).Count
Write-Host ("warm-pieces: end {0:HH:mm:ss}, {1} of {2} made" -f (Get-Date), $n, $Total)
