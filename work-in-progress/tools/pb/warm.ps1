# Engineer PB: TH's tools\th\warm.ps1 with -Store (pipes-ahead piece 2: `victory warm --used --store`, the pipelines
# made then stored into the cache's own pipeline library, one process at a time) and -All (the whole book, not --used).
# Makes a build's host pipelines ahead of the runs, offline, with exactly the environment a bench run of that build
# gets (its env.txt, or the bench base env plus -Add).
#   powershell -File warm.ps1 -Build pipes-1 -EnvFrom <env.txt> -Cache <PB cache folder> -Add "NAME=V;..." [-Store] [-Limit N]
# Heavy: start it only through safe-build.ps1 -Shell powershell, and only where it can end inside the test it runs
# beside: -Limit N makes N of those not made yet (resumable; with -Store, stores at most N of those made).
# Only PB's own cache folders (pipes-caches\*), never the shared bench cache.
param([string]$Build, [string]$EnvFrom, [string]$Cache, [string]$Add = '', [int]$Jobs = 8, [int]$Limit = 0, [switch]$Store, [switch]$All)
if ($Cache -notmatch 'pipes-caches') { Write-Host "warm.ps1 (PB): only PB's own cache folders (pipes-caches): $Cache refused"; exit 2 }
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
$a = @('warm', '--jobs', "$Jobs")
if (-not $All) { $a += '--used' }
if ($Store) { $a += '--store' }
if ($Limit -gt 0) { $a += @('--limit', "$Limit") }
Write-Host ("warm.ps1 (PB): {0} {1}, cache {2}, {3} switches set ({4})" -f $exe, ($a -join ' '), $Cache, @(Get-ChildItem env: | Where-Object Name -like 'VICTORY_*').Count, ($extra -join ';'))
$began = Get-Date
& $exe @a
Write-Host ("warm.ps1 (PB): exit {0}, {1:N0} s" -f $LASTEXITCODE, ((Get-Date) - $began).TotalSeconds)
exit $LASTEXITCODE
