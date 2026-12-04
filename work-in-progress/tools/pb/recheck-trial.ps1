# Engineer PB2 (2026-12-01): after prime-trial.ps1, runs the trial launcher's two start steps once more on the primed
# cache with their output kept (prime-trial.log lost it: a reader held the file), and shows by hashing every file of
# the cache's pipelines folder before and after that they change nothing. Then copy-trial.ps1 (the verification copy).
# Start it only through safe-build.ps1 -Shell powershell.
param(
    [string]$Cache = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial',
    [string]$Exe = 'E:\crash\victory-scarlett-5080-runs\pipes-1\victory.exe',
    [string]$Settings = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\trial-settings.json',
    [string]$Out = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\recheck-trial.log'
)
if ($Cache -notmatch '\\pipes-caches\\owner-trial$') { "refused: $Cache" | Out-File $Out -Append -Encoding utf8; exit 2 }
function Get-Hashes { $h = [ordered]@{}; Get-ChildItem -LiteralPath (Join-Path $Cache 'pipelines') -Recurse -File | Sort-Object FullName | ForEach-Object { $h[$_.FullName.Substring($Cache.Length)] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }; $h }
Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" }
$json = Get-Content -LiteralPath $Settings -Raw | ConvertFrom-Json
foreach ($p in $json.settings.PSObject.Properties) { Set-Item -Path "Env:$($p.Name)" -Value ([string]$p.Value) }
$env:VICTORY_CACHE_DIR = $Cache
$env:VICTORY_DATA_DIR = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-nodata'
$env:NO_COLOR = '1'
$archive = Join-Path $env:VICTORY_GAME_DIR 'shaders.rpf'
$before = Get-Hashes
$t = Get-Date; "== $(Get-Date -Format s) shaders (as the launcher's -PrewarmIfNeeded)" | Out-File $Out -Append -Encoding utf8
& $Exe shaders $archive *>&1 | ForEach-Object { "$_" } | Out-File $Out -Append -Encoding utf8
"== exit $LASTEXITCODE, $([int]((Get-Date) - $t).TotalSeconds) s" | Out-File $Out -Append -Encoding utf8
$t = Get-Date; "== $(Get-Date -Format s) warm --used --jobs 4 (as the launcher's -Pipelines)" | Out-File $Out -Append -Encoding utf8
& $Exe warm --used --jobs 4 *>&1 | ForEach-Object { "$_" } | Out-File $Out -Append -Encoding utf8
"== exit $LASTEXITCODE, $([int]((Get-Date) - $t).TotalSeconds) s" | Out-File $Out -Append -Encoding utf8
$after = Get-Hashes
$changed = @($before.Keys | Where-Object { $after[$_] -ne $before[$_] }) + @($after.Keys | Where-Object { -not $before.Contains($_) })
"== pipelines folder: $($before.Count) files before, $($after.Count) after; changed or new: $($changed.Count) $($changed -join ', ')" | Out-File $Out -Append -Encoding utf8
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'copy-trial.ps1')
exit $LASTEXITCODE
