# Engineer I5 (2026-12-02): the best-configuration trial's own cache, primed ahead as PB3 primed owner-trial-3
# (pipelines-ahead.md 5c/5g/5h). Heavy: start it ONLY through safe-build.ps1 -Shell powershell.
#   0. new folder <Cache>\pipelines: the BOOK (known-pipelines.bin, known-shaders.bin), the used list, the slow list
#      and the empty bad list copied from owner-trial-3 (only read). NOT its library, blobs or done/stored lists: those
#      belong to pipes-1's translations; all-1 makes its own.
#   0b. pb\union-used.py: used list = owner-trial-3's (3,841: his 2,066 + bench + the Series X 5) + the bench cache's
#       used keys it lacks (prison and open world), with their book records appended. Bench cache only read.
#   1. victory shaders <archive>            (all-1's translations)
#   2. victory warm --used --store --jobs 4 (THE priming)
#   3. victory shaders / 4. victory warm --used --jobs 4   (the launcher's own start steps; must say 0 to make)
#   5. robocopy <Cache> -> each <Cache>-verify-<name> (the copies the check runs may write into)
# Environment: exactly the launcher's (-ShowSettings JSON), every other VICTORY_* cleared, VICTORY_CACHE_DIR = <Cache>.
param(
    [string]$From = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-3',
    [string]$Bench = 'E:\crash\victory-scarlett-5080-runs\cache-async-study',
    [string]$Cache = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\best-trial-1',
    [string]$Exe = 'E:\crash\victory-scarlett-5080-runs\all-1\victory.exe',
    [string]$Settings = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\i5\launcher-settings.json',
    [string[]]$Verify = @('x-city-960', 'x-city-1080', 'x-prison'),
    [string]$Log = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\i5\prime-best.log'
)
$ErrorActionPreference = 'Continue'
function Say([string]$t) { $line = "{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $t; Write-Host $line; Add-Content -Path $Log -Value $line -Encoding utf8 }
if ($Cache -notmatch '\\pipes-caches\\best-trial-\d+$') { Say "refused: cache $Cache is not pipes-caches\best-trial-N"; exit 2 }
if (Test-Path -LiteralPath $Cache) { Say "refused: $Cache exists (never overwritten)"; exit 3 }
$playing = @(Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like 'E:\crash\victory-scarlett-5080\*' })
if ($playing.Count) { Say "refused: a game from the play tree is running ($($playing[0].Path))"; exit 4 }

# --- 0. copy of the book, used, slow and bad lists
$p = Join-Path $Cache 'pipelines'
New-Item -ItemType Directory -Force -Path $p | Out-Null
foreach ($f in 'known-pipelines.bin', 'known-shaders.bin', 'early-pipelines.txt', 'slow-pipelines.txt', 'warm-bad.txt') {
    $s = Join-Path $From "pipelines\$f"; $d = Join-Path $p $f
    Copy-Item -LiteralPath $s -Destination $d
    $ok = (Get-FileHash $s).Hash -eq (Get-FileHash $d).Hash
    Say ("step 0 copy {0}: {1:N0} B, equal {2}" -f $f, (Get-Item $d).Length, $ok)
    if (-not $ok) { Say 'ABORT: copy differs'; exit 5 }
}
# --- 0b. union with the bench's used list (PB2's tool)
& python -I 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\union-used.py' $p (Join-Path $Bench 'pipelines') $Log
if ($LASTEXITCODE -ne 0) { Say "ABORT: union-used exit $LASTEXITCODE"; exit 6 }

# --- environment: the launcher's, nothing else
Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" }
$json = Get-Content -LiteralPath $Settings -Raw | ConvertFrom-Json
$n = 0; foreach ($q in $json.settings.PSObject.Properties) { Set-Item -Path "Env:$($q.Name)" -Value ([string]$q.Value); $n++ }
$env:VICTORY_CACHE_DIR = $Cache
$env:VICTORY_DATA_DIR = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-nodata'   # never used by shaders/warm
$env:NO_COLOR = '1'
Say "environment: $n launcher settings + VICTORY_CACHE_DIR=$Cache; exe $Exe sha256 $((Get-FileHash $Exe -Algorithm SHA256).Hash)"
$archive = Join-Path $env:VICTORY_GAME_DIR 'shaders.rpf'
function Step([string]$name, [string[]]$a) {
    Say "$name : $Exe $($a -join ' ')"
    $t = Get-Date
    & $Exe @a *>&1 | ForEach-Object { "    $_" } | Out-File -FilePath $Log -Append -Encoding utf8
    $code = $LASTEXITCODE
    Say ("{0} : exit {1}, {2:N0} s" -f $name, $code, ((Get-Date) - $t).TotalSeconds)
    return $code
}
if ((Step 'step 1 shaders' @('shaders', $archive)) -ne 0) { exit 7 }
if ((Step 'step 2 warm --used --store (THE priming)' @('warm', '--used', '--store', '--jobs', '4')) -ne 0) { exit 8 }
if ((Step 'step 3 shaders (as his first start runs it)' @('shaders', $archive)) -ne 0) { exit 9 }
if ((Step 'step 4 warm --used (as every start runs it)' @('warm', '--used', '--jobs', '4')) -ne 0) { exit 10 }
Say 'primed.'

# --- 5. the verification copies
$a = Get-ChildItem -LiteralPath $Cache -Recurse -File | Measure-Object Length -Sum
foreach ($v in $Verify) {
    $to = "$Cache-verify-$v"
    if (Test-Path -LiteralPath $to) { Say "refused: $to exists"; exit 11 }
    & robocopy $Cache $to /E /COPY:DAT /DCOPY:T /R:1 /W:1 /NFL /NDL /NP /NJH /MT:8 | Out-Null
    $b = Get-ChildItem -LiteralPath $to -Recurse -File | Measure-Object Length -Sum
    Say ("step 5 copy {0}: {1} files {2:N0} B (source {3} files {4:N0} B) {5}" -f $to, $b.Count, $b.Sum, $a.Count, $a.Sum, $(if ($a.Count -eq $b.Count -and $a.Sum -eq $b.Sum) { 'whole.' } else { 'NOT WHOLE' }))
}
exit 0
