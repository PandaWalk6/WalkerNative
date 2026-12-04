# powershell -File run.ps1 <label> <seconds> "<NAME=V;NAME=V>"   (waits for any running game, runs the replay bench)
param([string]$Label, [int]$Seconds = 150, [string]$Set = '')
$mutex = New-Object System.Threading.Mutex($false, 'victory-bench-lock')
try { [void]$mutex.WaitOne() } catch [System.Threading.AbandonedMutexException] { }
while (Get-Process victory -ErrorAction SilentlyContinue) { Start-Sleep 5 }
$extra = @('VICTORY_GRAPHICS_NO_BACK=1', 'VICTORY_STORE_BESIDE=1') + ($Set.Split(';') | Where-Object { $_ })
$names = $extra | ForEach-Object { $_.Split('=')[0] }
$base = Get-Content 'E:\crash\victory-scarlett-5080-runs\bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt' | Where-Object {
    $n = $_.Split('=')[0]
    $_ -and $n -notin @('VICTORY_AB', 'VICTORY_CAPTURE', 'VICTORY_DATA_DIR', 'VICTORY_GAME_DIR') -and $n -notin $names }
$more = ($base + $extra) -join ';'
$console = 'series-s'
$rt = if ($more -match 'VICTORY_BVH_BUILDER=1') { 'ON' } else { 'OFF' }
$info = 'Xbox ' + ($console -replace 'series-', 'Series ').ToUpper().Replace('SERIES','Series') + ' profile, ray tracing ' + $rt
$banner = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList ('-NoProfile -ExecutionPolicy Bypass -File E:/crash/victory-scarlett-5080-runs/fault-sites/tools/banner.ps1 -Who "MEASUREMENT engineer - round 23 build - copy cost anatomy" -Label "' + $Label + '" -Info "' + $info + '" -Build candidate-5080-measure -Set "' + $Set + '"')
Write-Host "=== RUNNING: MEASUREMENT engineer - round 23 build - copy cost anatomy | $Label | $Set ==="
Set-Location 'E:\crash\victory-scarlett-5080'
& powershell -File scripts\play-3070.ps1 -Game E:\crash\game\game_scarlett_master.exe -GpuProfile RTX5080 -Console $console -WindowMax 960x540 -Bench $Label -BenchSeconds $Seconds -BenchmarkExecutable 'E:\crash\victory-scarlett-5080-runs\candidate-5080-measure\victory.exe' -More $more
if ($banner) { Stop-Process -Id $banner.Id -Force -ErrorAction SilentlyContinue }
$mutex.ReleaseMutex()
