# Engineer PB3 (2026-12-02): trial cache 3 = trial cache 2 + the pipelines pb-trial2-x-city (Series X) drew with that
# neither used list had (the lead's brief, step 4: ONE more priming round). Heavy: start it ONLY through
# safe-build.ps1 -Shell powershell.
#   0. robocopy owner-trial-2 -> owner-trial-3 (never overwrites; count and bytes checked). owner-trial-2 only read.
#   0b. used list = owner-trial-2's (its order) + the keys of owner-trial-2-verify's list it lacks, appended. The book
#       is NOT changed: pb-trial2-x-city left the verify copy's book byte-equal to trial 2's (every used key is in it).
#   2. victory warm --used --store --jobs 4 (THE priming: only the new keys are to make)
#   3. victory shaders <archive>   4. victory warm --used --jobs 4   (the launcher's own start steps)
#   5. copy-trial.ps1 owner-trial-3 -> owner-trial-3-verify (the copy one verification run may write into)
# Environment: exactly the trial launcher's (trial-settings.json), every other VICTORY_* cleared, VICTORY_CACHE_DIR =
# owner-trial-3. The exe's output goes to the log through ONE handle per step (nobody may read the log while it runs).
param(
    [string]$From = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-2',
    [string]$RunCopy = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-2-verify',
    [string]$Cache = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-3',
    [string]$Exe = 'E:\crash\victory-scarlett-5080-runs\pipes-1\victory.exe',
    [string]$Settings = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\trial-settings.json',
    [string]$Log = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\prime-trial3.log'
)
$ErrorActionPreference = 'Continue'
function Say([string]$t) { $line = "{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $t; Write-Host $line; Add-Content -Path $Log -Value $line -Encoding utf8 }
if ($Cache -notmatch '\\pipes-caches\\owner-trial-3$') { Say "refused: cache $Cache is not pipes-caches\owner-trial-3"; exit 2 }
if (Test-Path -LiteralPath $Cache) { Say "refused: $Cache exists (never overwritten)"; exit 3 }
$playing = @(Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like 'E:\crash\victory-scarlett-5080\*' })
if ($playing.Count) { Say "refused: a game from the play tree is running ($($playing[0].Path))"; exit 4 }
foreach ($f in 'known-pipelines.bin', 'known-shaders.bin') {
    if ((Get-FileHash (Join-Path $From "pipelines\$f")).Hash -ne (Get-FileHash (Join-Path $RunCopy "pipelines\$f")).Hash) { Say "refused: $f of the run copy differs from trial 2's (the book grew: union needed)"; exit 5 }
}

# --- 0. copy
$t = Get-Date
& robocopy $From $Cache /E /COPY:DAT /DCOPY:T /R:1 /W:1 /NFL /NDL /NP /NJH /MT:8 | Out-Null
$rc = $LASTEXITCODE
$a = Get-ChildItem -LiteralPath $From -Recurse -File | Measure-Object Length -Sum
$b = Get-ChildItem -LiteralPath $Cache -Recurse -File | Measure-Object Length -Sum
Say ("step 0 copy: robocopy exit {0}; from {1} files {2:N0} B; to {3} files {4:N0} B; {5:N0} s" -f $rc, $a.Count, $a.Sum, $b.Count, $b.Sum, ((Get-Date) - $t).TotalSeconds)
if ($rc -ge 8 -or $a.Count -ne $b.Count -or $a.Sum -ne $b.Sum) { Say 'ABORT: COPY NOT WHOLE'; exit 6 }

# --- 0b. used list
$list = Join-Path $Cache 'pipelines\early-pipelines.txt'
$old = @([IO.File]::ReadAllLines((Join-Path $From 'pipelines\early-pipelines.txt')) | Where-Object { $_.Trim() })
$seen = @{}; foreach ($k in $old) { $seen[$k.Trim()] = 1 }
$new = @([IO.File]::ReadAllLines((Join-Path $RunCopy 'pipelines\early-pipelines.txt')) | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $seen.ContainsKey($_) })
$bytes = [IO.File]::ReadAllBytes($list)
$sep = if ($bytes.Length -and $bytes[$bytes.Length - 1] -eq 10) { '' } else { "`n" }
$tail = $sep + ($new -join "`n") + $(if ($sep) { '' } else { "`n" })
$out = New-Object IO.FileStream($list, [IO.FileMode]::Append)
$add = [Text.Encoding]::ASCII.GetBytes($tail); $out.Write($add, 0, $add.Length); $out.Close()
$check = @([IO.File]::ReadAllLines($list) | Where-Object { $_.Trim() })
Say ("step 0b used list: {0} (trial 2) + {1} from the run copy = {2} lines: {3}" -f $old.Count, $new.Count, $check.Count, ($new -join ','))
if ($check.Count -ne $old.Count + $new.Count) { Say 'ABORT: used list count'; exit 7 }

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
    & $Exe @a *>&1 | ForEach-Object { "    $_" } | Out-File -FilePath $Log -Append -Encoding utf8
    $code = $LASTEXITCODE
    Say ("{0} : exit {1}, {2:N0} s" -f $name, $code, ((Get-Date) - $t).TotalSeconds)
    return $code
}
if ((Step 'step 2 warm --used --store (THE priming)' @('warm', '--used', '--store', '--jobs', '4')) -ne 0) { exit 8 }
if ((Step 'step 3 shaders (as his first start runs it)' @('shaders', $archive)) -ne 0) { exit 9 }
if ((Step 'step 4 warm --used (as every start runs it)' @('warm', '--used', '--jobs', '4')) -ne 0) { exit 10 }
Say 'primed.'

# --- 5. the verification copy
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'copy-trial.ps1') -From $Cache -To "$Cache-verify" -Log $Log
exit $LASTEXITCODE
