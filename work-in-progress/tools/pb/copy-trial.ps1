# Engineer PB2 (2026-12-01): a full COPY of the primed trial cache for one verification run, so that the trial cache
# itself stays exactly as primed (a run adds to its cache). Never overwrites: refuses if the target exists.
# Heavy on the disk (some 100,000 translation files): start it only through safe-build.ps1 -Shell powershell.
param(
    [string]$From = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial',
    [string]$To = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\owner-trial-verify',
    [string]$Log = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pb\copy-trial.log'
)
function Say([string]$t) { $line = "{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $t; Write-Host $line; Add-Content -Path $Log -Value $line -Encoding utf8 }
if ($To -notmatch '\\pipes-caches\\owner-trial(-\d+)?-verify(-\d+)?$' -or $From -notmatch '\\pipes-caches\\owner-trial(-\d+)?$') { Say "refused: $From -> $To"; exit 2 }
if (Test-Path -LiteralPath $To) { Say "refused: $To exists (never overwritten)"; exit 3 }
$t = Get-Date
& robocopy $From $To /E /COPY:DAT /DCOPY:T /R:1 /W:1 /NFL /NDL /NP /NJH /MT:8 | Out-Null
$rc = $LASTEXITCODE
$a = Get-ChildItem -LiteralPath $From -Recurse -File | Measure-Object Length -Sum
$b = Get-ChildItem -LiteralPath $To -Recurse -File | Measure-Object Length -Sum
Say ("robocopy exit {0}; from {1} files {2:N0} B; to {3} files {4:N0} B; {5:N0} s" -f $rc, $a.Count, $a.Sum, $b.Count, $b.Sum, ((Get-Date) - $t).TotalSeconds)
if ($rc -ge 8 -or $a.Count -ne $b.Count -or $a.Sum -ne $b.Sum) { Say 'COPY NOT WHOLE'; exit 4 }
foreach ($f in 'pipelines\host-pipelines.bin', 'pipelines\early-pipelines.txt', 'pipelines\static-samplers.txt') {
    $p = Join-Path $From $f; $q = Join-Path $To $f
    if (Test-Path -LiteralPath $p) { if ((Get-FileHash $p).Hash -ne (Get-FileHash $q).Hash) { Say "COPY DIFFERS: $f"; exit 5 } }
}
Say 'copy whole.'
exit 0
