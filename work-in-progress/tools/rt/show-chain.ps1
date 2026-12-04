# (Engineer RT3) runs the given labels one after another through run.ps1 (each waits its turn in the queue), each
# with its set file tools\rt\run-<set>.set, its commit log (commitlog.ps1) and its output in tools\rt\run-<label>.out.
#   powershell -File show-chain.ps1 -Runs "rt-show-off-prison=show-off,rt-show-on-prison=show-on" [-Seconds 420]
#     [-Saves bench-saves] [-Console series-s] [-Window 1920x1080] [-Who "..."]
param([string]$Runs, [int]$Seconds = 420, [string]$Saves = 'bench-saves', [string]$Console = 'series-s', [string]$Window = '1920x1080', [string]$Who = 'RT3 rays picture comparison')
$t = $PSScriptRoot
foreach ($r in $Runs.Split(',')) {
    $label, $setName = $r.Split('=')
    $set = (Get-Content (Join-Path $t "run-$setName.set") -Raw).Trim()
    $log = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $t 'commitlog.ps1'), '-Label', $label)
    Write-Host ("{0:HH:mm:ss} queue {1}" -f (Get-Date), $label)
    powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 $label $Seconds $set -Saves $Saves -Build rays-6 -ConsoleProfile $Console -Window $Window -Who "$Who ($label)" *> (Join-Path $t "run-$label.out")
    Write-Host ("{0:HH:mm:ss} done {1} exit {2}" -f (Get-Date), $label, $LASTEXITCODE)
}
