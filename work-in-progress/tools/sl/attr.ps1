# (Engineer S1) One attribution job of lineattr.py on a crit trace; start ONLY through ..\safe-build.ps1 -Shell powershell:
#   powershell -File ..\safe-build.ps1 -Shell powershell -Who "engineer S1 (attribution)" "& 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\sl\attr.ps1' tx-ab2-s-city"
param([string]$Trace, [string]$Extra = '')
$out = "E:\crash\victory-scarlett-5080-runs\fault-sites\tools\sl\attr-$Trace.txt"
$json = "E:\crash\victory-scarlett-5080-runs\fault-sites\tools\sl\attr-$Trace.json"
Set-Location 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\sl'
$args2 = @('-I', 'lineattr.py', $Trace, '--json', $json, '--detail', '40') + ($Extra.Split(' ') | Where-Object { $_ })
& python @args2 *> $out
exit $LASTEXITCODE
