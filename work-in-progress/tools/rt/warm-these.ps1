# (RT2) warm.ps1's exact environment (RT1's script, same base env and -SetFile), then `victory warm --these <indices>`
# in one process with its log kept: why pipelines get no host pipeline. Heavy: only through safe-build.ps1.
param([string]$Build, [string]$SetFile, [string]$These, [string]$Log)
$Set = ((Get-Content $SetFile) -join ';').Trim(';')
$extra = @('VICTORY_GRAPHICS_NO_BACK=1', 'VICTORY_STORE_BESIDE=1') + @($Set.Split(';') | Where-Object { $_ })
$names = $extra | ForEach-Object { $_.Split('=')[0] }
$base = (Get-Content 'E:\crash\victory-scarlett-5080-runs\bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt') -join ';'
$skip = @('VICTORY_AB', 'VICTORY_CAPTURE', 'VICTORY_DATA_DIR', 'VICTORY_GAME_DIR')
foreach ($pair in $base.Split(';')) {
    $i = $pair.IndexOf('='); if ($i -le 0) { continue }
    $n = $pair.Substring(0, $i)
    if ($n -in $skip -or $n -in $names) { continue }
    Set-Item -Path "env:$n" -Value $pair.Substring($i + 1)
}
foreach ($x in $extra) { $i = $x.IndexOf('='); Set-Item -Path ("env:" + $x.Substring(0, $i)) -Value $x.Substring($i + 1) }
if ($env:VICTORY_CACHE_DIR -notmatch 'rays-caches') { Write-Host "refused: cache $env:VICTORY_CACHE_DIR"; exit 2 }
$exe = "E:\crash\victory-scarlett-5080-runs\$Build\victory.exe"
$p = Start-Process -FilePath $exe -ArgumentList @('warm', '--these', $These) -NoNewWindow -Wait -PassThru -RedirectStandardOutput "$Log.out" -RedirectStandardError "$Log.err"
Write-Host "warm-these (RT2): exit $($p.ExitCode)"
exit $p.ExitCode
