# Engineer TH: makes a build's host pipelines (and their translations) ahead of the runs, offline, with exactly the
# environment a bench run of that build gets, so the runs that follow are warm without a warm-up run in the game slot.
#   powershell -File warm.ps1 -Build thin-1 -EnvFrom <a bench folder's env.txt> -Cache <cache folder> -Add "NAME=V;NAME=V"
# Runs `victory warm --used` (the pipelines earlier runs drew with first, early-pipelines.txt of the cache's book).
# Heavy: start it only through safe-build.ps1 -Shell powershell, and only where it can end inside the test it runs
# beside (run.ps1 starts no test while a victory.exe lives): -Limit N makes N of those not made yet (resumable).
param([string]$Build, [string]$EnvFrom, [string]$Cache, [string]$Add = '', [int]$Jobs = 8, [int]$Limit = 0)
$skip = @('VICTORY_AB', 'VICTORY_CAPTURE', 'VICTORY_CAPTURE_FRAMES', 'VICTORY_CRIT_TRACE', 'VICTORY_DATA_DIR', 'VICTORY_CACHE_DIR',
          'VICTORY_PRESENT_TRACE_DIR', 'VICTORY_AUTO_INPUT', 'VICTORY_KEYS', 'VICTORY_KEYS_FRAME', 'VICTORY_KEYS_ONLY')
$extra = @($Add.Split(';') | Where-Object { $_ })
$extraNames = $extra | ForEach-Object { $_.Split('=')[0] }
foreach ($line in Get-Content $EnvFrom) {
    $i = $line.IndexOf('='); if ($i -le 0) { continue }
    $n = $line.Substring(0, $i); $v = $line.Substring($i + 1)
    if ($n -in $skip -or $n -in $extraNames) { continue }
    Set-Item -Path "env:$n" -Value $v
}
foreach ($x in $extra) { $i = $x.IndexOf('='); Set-Item -Path ("env:" + $x.Substring(0, $i)) -Value $x.Substring($i + 1) }
$env:VICTORY_CACHE_DIR = $Cache
$exe = "E:\crash\victory-scarlett-5080-runs\$Build\victory.exe"
Write-Host ("warm.ps1: {0} warm --used --jobs {1}, cache {2}, {3} switches set ({4})" -f $exe, $Jobs, $Cache, @(Get-ChildItem env: | Where-Object Name -like 'VICTORY_*').Count, ($extra -join ';'))
$began = Get-Date
if ($Limit -gt 0) { & $exe warm --used --jobs $Jobs --limit $Limit } else { & $exe warm --used --jobs $Jobs }
Write-Host ("warm.ps1: exit {0}, {1:N0} s" -f $LASTEXITCODE, ((Get-Date) - $began).TotalSeconds)
exit $LASTEXITCODE
