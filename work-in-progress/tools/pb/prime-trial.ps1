# Engineer PB2 (2026-12-01): primes the cache of the owner's trial launcher (Play-5080-pipes-trial.cmd) offline.
# Heavy: start it ONLY through safe-build.ps1 -Shell powershell.
#   0. COPIES the owner's play cache's pipeline files (library, used list, the book they need, slow list, bad list)
#      into a NEW folder. His cache is only read: files copied, sizes/times checked before and after, every copy
#      compared with its source by SHA256. Refuses if the target exists or a game from his play tree is running.
#   1. victory shaders <archive> --jobs 8          (translations for this exe, so his first start has them)
#   2. victory warm --used --store --jobs 4         (THE priming: used pipelines made and stored under the order)
#   3. victory shaders <archive>                    (as the launcher's -PrewarmIfNeeded runs it: his first start's cost)
#   4. victory warm --used --jobs 4                 (as the launcher's -Pipelines runs it each start: expect 0 to make)
# Environment: exactly the trial launcher's (trial-settings.json, from play-3070.ps1 -ShowSettings), every other
# VICTORY_* cleared, VICTORY_CACHE_DIR = the trial cache. The stamp file launcher-shaders-verified.txt is NOT written:
# play-3070.ps1 writes it itself at his first start (step 3 measures what that costs).
param(
    [string]$Cache = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial',
    [string]$Exe = 'E:\crash\victory-scarlett-5080-runs\pipes-1\victory.exe',
    [string]$Settings = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\trial-settings.json',
    [string]$Log = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\prime-trial.log'
)
$ErrorActionPreference = 'Continue'
function Say([string]$t) { $line = "{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $t; Write-Host $line; Add-Content -Path $Log -Value $line -Encoding utf8 }
$his = Join-Path $env:LOCALAPPDATA 'victory-scarlett-5080\cache'
if ($Cache -notmatch '\\pipes-caches\\owner-trial$') { Say "refused: cache $Cache is not pipes-caches\owner-trial"; exit 2 }
if ($Cache.TrimEnd('\') -ieq $his.TrimEnd('\')) { Say 'refused: that is the play cache'; exit 2 }
if (Test-Path -LiteralPath $Cache) { Say "refused: $Cache exists (never overwritten)"; exit 3 }
$playing = @(Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like 'E:\crash\victory-scarlett-5080\*' })
if ($playing.Count) { Say "refused: a game from the play tree is running ($($playing[0].Path)): his cache may be changing"; exit 4 }

# --- 0. copy (his cache read only)
$src = Join-Path $his 'pipelines'
$dst = Join-Path $Cache 'pipelines'
$files = 'known-pipelines.bin', 'known-shaders.bin', 'host-pipelines.bin', 'early-pipelines.txt', 'slow-pipelines.txt', 'warm-bad.txt'
$before = @{}; foreach ($f in $files) { $i = Get-Item -LiteralPath (Join-Path $src $f); $before[$f] = "$($i.Length)|$($i.LastWriteTimeUtc.Ticks)" }
New-Item -ItemType Directory -Force -Path $dst | Out-Null
$t0 = Get-Date
foreach ($f in $files) { [IO.File]::Copy((Join-Path $src $f), (Join-Path $dst $f), $false) }
foreach ($f in $files) {
    $i = Get-Item -LiteralPath (Join-Path $src $f)
    if ("$($i.Length)|$($i.LastWriteTimeUtc.Ticks)" -ne $before[$f]) { Say "ABORT: $f changed in his cache during the copy"; exit 5 }
    $a = (Get-FileHash -LiteralPath (Join-Path $src $f) -Algorithm SHA256).Hash
    $b = (Get-FileHash -LiteralPath (Join-Path $dst $f) -Algorithm SHA256).Hash
    if ($a -ne $b) { Say "ABORT: copy of $f differs from its source"; exit 5 }
    Say ("copied {0} ({1:N0} B, sha256 {2}...)" -f $f, $i.Length, $a.Substring(0, 16))
}
Say ("step 0 copy: {0:N0} s; his cache unchanged (sizes and write times as before)" -f ((Get-Date) - $t0).TotalSeconds)

# --- environment: the trial launcher's, nothing else
Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" }
$json = Get-Content -LiteralPath $Settings -Raw | ConvertFrom-Json
$n = 0; foreach ($p in $json.settings.PSObject.Properties) { Set-Item -Path "Env:$($p.Name)" -Value ([string]$p.Value); $n++ }
$env:VICTORY_CACHE_DIR = $Cache
$env:VICTORY_DATA_DIR = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-nodata'   # never used by shaders/warm
$env:NO_COLOR = '1'
Say "environment: $n launcher settings + VICTORY_CACHE_DIR=$Cache; exe $Exe sha256 $((Get-FileHash $Exe -Algorithm SHA256).Hash)"
$archive = Join-Path $env:VICTORY_GAME_DIR 'shaders.rpf'

function Step([string]$name, [string[]]$a) {
    Say "$name : $Exe $($a -join ' ')"
    $t = Get-Date
    & $Exe @a 2>&1 | ForEach-Object { $s = "$_"; if ($s -match 'made|store|pipelines known|translat|shader|error|warn|bad|fail|panick' -or $s -notmatch ' INFO ') { Add-Content -Path $Log -Value ("    " + $s) -Encoding utf8 } }
    $code = $LASTEXITCODE
    Say ("{0} : exit {1}, {2:N0} s" -f $name, $code, ((Get-Date) - $t).TotalSeconds)
    return $code
}
if ((Step 'step 1 shaders (cold)' @('shaders', $archive, '--jobs', '8')) -ne 0) { exit 6 }
if ((Step 'step 2 warm --used --store (THE priming)' @('warm', '--used', '--store', '--jobs', '4')) -ne 0) { exit 7 }
if ((Step 'step 3 shaders (as his first start runs it)' @('shaders', $archive)) -ne 0) { exit 8 }
if ((Step 'step 4 warm --used (as every start runs it)' @('warm', '--used', '--jobs', '4')) -ne 0) { exit 9 }
Say 'primed.'
exit 0
