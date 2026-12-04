# pw-slice.ps1 (PW1): one slice of the offline make into the store cache pw-caches\store-x (made from pw-caches\gold
# first if it is not there). Start ONLY through safe-build.ps1, e.g.
#   powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Shell powershell -Who 'PW1 (pipeline store slice)' "& powershell -NoProfile -ExecutionPolicy Bypass -File 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pw\pw-slice.ps1' -Limit 1500; exit `$LASTEXITCODE"
# -Limit 0: no limit (the whole). -Created series-x once a store run has written created-series-x.txt.
param([int]$Limit = 1500, [int]$Jobs = 8, [switch]$Used, [string]$Created = '')
$runs = 'E:\crash\victory-scarlett-5080-runs'
$cache = "$runs\pw-caches\store-x"
if (-not (Test-Path "$cache\pipelines\host-pipelines.bin")) {
    & 'C:\Program Files\Git\bin\bash.exe' "/e/crash/victory-scarlett-5080-runs/fault-sites/tools/pw/pw-cache.sh" "/e/crash/victory-scarlett-5080-runs/pw-caches/gold" "/e/crash/victory-scarlett-5080-runs/pw-caches/store-x" 2>&1 | ForEach-Object { "$_" } | Add-Content "$runs\fault-sites\tools\pw\warm-store-x.log"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
$a = @{ Cache = $cache; Limit = $Limit; Jobs = $Jobs; Created = $Created }
if ($Used) { $a.Used = $true }
& "$runs\fault-sites\tools\pw\pw-warm.ps1" @a
exit $LASTEXITCODE
