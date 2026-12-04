# pw-warm.ps1 (PW1): the offline make of pipelines into the pipeline store of a PW1 cache folder, in the environment of
# the route runs (so that the stored files are found by the names a run asks for: translation and root signature depend
# on the run's switches). Resumable at any point: `victory warm` skips what warm-done.txt lists under the same
# fingerprint; every pipeline is its own file, written when made.
#   one slice:  powershell -File pw-warm.ps1 -Cache <folder> -Limit 1500 [-Used] [-Created series-x] [-Jobs 8]
#   the whole:  powershell -File pw-warm.ps1 -Cache <folder> -Created series-x -Jobs 12
# Run it ONLY through safe-build.ps1 (it is hours of all processors). Its child processes run at idle priority.
param(
    [Parameter(Mandatory)][string]$Cache,
    [string]$Build = 'pwait-6',
    [int]$Limit = 0,
    [int]$Jobs = 8,
    [switch]$Used,
    [string]$Created = '',
    [string]$Log = ''
)
$runs = 'E:\crash\victory-scarlett-5080-runs'
if (-not $Cache.StartsWith("$runs\pw-caches\")) { throw "only PW1's own cache folders (pw-caches\...), not $Cache" }
if (-not (Test-Path "$Cache\pipelines\known-pipelines.bin")) { throw "no cache with a book at $Cache" }
if (Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -notlike "*\$Build\victory.exe" }) { throw 'a game is running: not beside it' }
if (-not $Log) { $Log = "$runs\fault-sites\tools\pw\warm-$(Split-Path -Leaf $Cache).log" }
# The route runs' settings (pw-sbase-x-city), less what only a game run uses, then the store's.
$skip = @('VICTORY_CAPTURE', 'VICTORY_CAPTURE_FRAMES', 'VICTORY_PAD_REPLAY', 'VICTORY_KEYS', 'VICTORY_KEYS_FRAME', 'VICTORY_KEYS_ONLY',
    'VICTORY_ONE_PAD', 'VICTORY_AUTO_INPUT', 'VICTORY_PRESENT_TRACE_DIR', 'VICTORY_PIPELINE_UNSEEN', 'VICTORY_PIPELINE_CAPTURES',
    'VICTORY_DATA_DIR', 'VICTORY_AB', 'VICTORY_CACHE_DIR')
Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" }
foreach ($line in Get-Content "$runs\bench-pw-sbase-x-city\env.txt") {
    $k, $v = $line.Split('=', 2)
    if ($k -like 'VICTORY_*' -and $k -notin $skip -and $null -ne $v) { Set-Item -Path "Env:$k" -Value $v }
}
$env:VICTORY_CACHE_DIR = $Cache
$env:VICTORY_PIPELINE_STORE = '1'
$env:VICTORY_SAMPLER_ORDER = '1'
$env:VICTORY_SAMPLERS_MADE = '1'
$a = @('warm', '--jobs', "$Jobs")
if ($Limit -gt 0) { $a += @('--limit', "$Limit") }
if ($Used) { $a += '--used' }
if ($Created) { $a += @('--created', $Created) }
$began = Get-Date
Add-Content -Path $Log -Value ("=== {0:yyyy-MM-dd HH:mm:ss} {1}\victory.exe {2} (cache {3})" -f $began, $Build, ($a -join ' '), $Cache)
& "$runs\$Build\victory.exe" @a 2>&1 | ForEach-Object { "$_" } | Add-Content -Path $Log
$code = $LASTEXITCODE
$files = @(Get-ChildItem "$Cache\pipelines" -Directory -Filter 'pipeline-store-v1*' | ForEach-Object { Get-ChildItem $_.FullName -File }).Count
Add-Content -Path $Log -Value ("=== {0:HH:mm:ss} exit {1}, {2:N0} s; store files now {3}" -f (Get-Date), $code, ((Get-Date) - $began).TotalSeconds, $files)
exit $code
