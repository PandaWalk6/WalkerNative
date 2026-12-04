# Engineer RT1 (after PB's tools\pb\warm.ps1 and TH's tools\th\warm.ps1): `victory warm --used [--store]` offline, with
# EXACTLY the environment run.ps1 gives a bench run with the same -Set: the bench base env (less AB, CAPTURE,
# DATA_DIR, GAME_DIR and the names -Set gives), VICTORY_GRAPHICS_NO_BACK=1, VICTORY_STORE_BESIDE=1, then -Set. The
# translation key holds every translator switch's value (rays on and off are two translation sets: PROBE_RAYS).
#   powershell -File warm.ps1 -Build rays-1 (-Set "<the run's -Set>" | -SetFile <file, one NAME=V a line>) [-Store] [-Limit N] [-Jobs 8]
# -Set must name VICTORY_CACHE_DIR, and it must be one of RT1's (rays-caches\*). Heavy: only through safe-build.ps1.
param([string]$Build, [string]$Set = '', [string]$SetFile = '', [int]$Jobs = 8, [int]$Limit = 0, [switch]$Store)
if ($SetFile) { $Set = ((Get-Content $SetFile) -join ';').Trim(';') }
$extra = @('VICTORY_GRAPHICS_NO_BACK=1', 'VICTORY_STORE_BESIDE=1') + @($Set.Split(';') | Where-Object { $_ })
$names = $extra | ForEach-Object { $_.Split('=')[0] }
$cache = ($extra | Where-Object { $_.StartsWith('VICTORY_CACHE_DIR=') } | Select-Object -Last 1)
if (-not $cache -or $cache -notmatch 'rays-caches') { Write-Host "warm.ps1 (RT1): -Set must name VICTORY_CACHE_DIR in rays-caches: '$cache' refused"; exit 2 }
$base = (Get-Content 'E:\crash\victory-scarlett-5080-runs\bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt') -join ';'
$skip = @('VICTORY_AB', 'VICTORY_CAPTURE', 'VICTORY_DATA_DIR', 'VICTORY_GAME_DIR')
foreach ($pair in $base.Split(';')) {
    $i = $pair.IndexOf('='); if ($i -le 0) { continue }
    $n = $pair.Substring(0, $i)
    if ($n -in $skip -or $n -in $names) { continue }
    Set-Item -Path "env:$n" -Value $pair.Substring($i + 1)
}
foreach ($x in $extra) { $i = $x.IndexOf('='); Set-Item -Path ("env:" + $x.Substring(0, $i)) -Value $x.Substring($i + 1) }
$exe = "E:\crash\victory-scarlett-5080-runs\$Build\victory.exe"
$a = @('warm', '--jobs', "$Jobs", '--used')
if ($Store) { $a += '--store' }
if ($Limit -gt 0) { $a += @('--limit', "$Limit") }
$vars = @(Get-ChildItem env: | Where-Object Name -like 'VICTORY_*' | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" })
Write-Host ("warm.ps1 (RT1): {0} {1}, {2} switches set; cache {3}" -f $exe, ($a -join ' '), $vars.Count, $env:VICTORY_CACHE_DIR)
Write-Host ("warm.ps1 (RT1): env " + ($vars -join ';'))
$began = Get-Date
& $exe @a
Write-Host ("warm.ps1 (RT1): exit {0}, {1:N0} s" -f $LASTEXITCODE, ((Get-Date) - $began).TotalSeconds)
exit $LASTEXITCODE
