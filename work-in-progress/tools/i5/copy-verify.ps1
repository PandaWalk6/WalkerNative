# (I5) one more verification copy of best-trial-1 (only read): robocopy, count and bytes checked. Through safe-build.
param([string]$Name)
$src = 'E:\crash\victory-scarlett-5080-runs\pipes-caches\best-trial-1'; $to = "$src-verify-$Name"
if (Test-Path -LiteralPath $to) { Write-Host "refused: $to exists"; exit 3 }
& robocopy $src $to /E /COPY:DAT /DCOPY:T /R:1 /W:1 /NFL /NDL /NP /NJH /MT:8 | Out-Null
$a = Get-ChildItem -LiteralPath $src -Recurse -File | Measure-Object Length -Sum; $b = Get-ChildItem -LiteralPath $to -Recurse -File | Measure-Object Length -Sum
Write-Host ("copy {0}: {1} files {2:N0} B (source {3} files {4:N0} B) {5}" -f $to, $b.Count, $b.Sum, $a.Count, $a.Sum, $(if ($a.Count -eq $b.Count -and $a.Sum -eq $b.Sum) { 'whole.' } else { 'NOT WHOLE' }))
exit $(if ($a.Count -eq $b.Count -and $a.Sum -eq $b.Sum) { 0 } else { 6 })
