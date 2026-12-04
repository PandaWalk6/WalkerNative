# dl-run.ps1 (engineer DL1): one DLSS test of the prison save (bench-saves) on the SERIES X profile through run.ps1,
# so it waits its turn in the queue like any test (one game at a time). Series X only: the owner's rule of 2026-12-03
# is "no more series s tests". Settings: the lead's sweep base (settings-lead-sweep-base.txt), the Series X arena
# settings as route-run.ps1 gives them, captures, and -Extra.
#   powershell -File dl-run.ps1 <dl-label> -Build dlss-1 [-Extra "VICTORY_DLSS=quality;VICTORY_DLSS_OUTPUT=2560x1440"] [-Seconds 240]
param(
    [Parameter(Mandatory, Position = 0)][string]$Label,
    [Parameter(Mandatory)][string]$Build,
    [string]$Extra = '',
    [ValidateRange(60, 300)][int]$Seconds = 240,
    # The lead's Series X prison bench (lead-bench-x-prison) captured these: the same frames compare stills.
    [string]$Frames = '2048,2825,3450,3950,4450,5450,6450',
    # Timing runs: no captures at all (no PNGs, no ops listings of the listed frames).
    [switch]$NoCapture
)
if (-not $Label.StartsWith('dl-')) { throw "DL1's labels start with dl- ('$Label')" }
$tools = Split-Path -Parent $PSScriptRoot
$runs = Split-Path -Parent (Split-Path -Parent $tools)
if (-not (Test-Path "$runs\$Build\victory.exe")) { throw "no build folder '$Build' with a victory.exe under $runs" }
$set = (Get-Content "$tools\settings-lead-sweep-base.txt" -Raw).Trim()
$set += ';VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048'
# (No VICTORY_CAPTURE_WORLD: it saves every 8th frame in the world, which costs frame time; dl-x1/x2 had it.)
if (-not $NoCapture) { $set += ";VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-$Label;VICTORY_CAPTURE_FRAMES=$Frames" }
if ($Extra) { $set += ';' + $Extra.Trim(';') }
Set-Location $tools
# run.ps1 in a process of its own (as route-run.ps1 does): the queue finds waiting tests by a command line holding
# "\run.ps1 <label>", and this script's own ("dl-run.ps1") is not one, so the others would not see this test wait.
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\run.ps1" $Label -Seconds $Seconds -Set $set -Saves bench-saves -Build $Build -ConsoleProfile series-x -Who 'DLSS - engineer DL1'
