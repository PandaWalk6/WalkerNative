# run-pieces.ps1 (engineer TP1): pieces.py on one trace, through safe-build (it waits for a safe moment).
#   powershell -File run-pieces.ps1 <label>
param([Parameter(Mandatory, Position = 0)][string]$Label)
$tp = $PSScriptRoot
$job = "python $tp\pieces.py $Label *> $tp\pieces-$Label.txt; exit `$LASTEXITCODE"
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tp\..\safe-build.ps1" -Shell powershell $job -Who TP1
