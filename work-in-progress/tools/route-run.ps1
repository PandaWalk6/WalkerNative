# route-run.ps1 (lead, 2026-12-03): one Series X city test on the MOVING route = the owner's recorded controller
# (fault-sites\routes\owner-city-1.pad: about six minutes on foot with the camera moving, then driving), replayed by
# the wall clock. A replay does not follow the same path twice (measured: two replays of it differ by 8 ms of
# median), so a moving test compares its two sides INSIDE one run: pass -Extra "VICTORY_X=1;VICTORY_AB=10,VICTORY_X"
# and read it with  python tools\th\abstab.py <label> VICTORY_X . Settings that cannot switch in a run need
# several runs each and are read by their counters as much as by frame time.
#
#   powershell -File route-run.ps1 <label> -Build <folder under runs> [-Extra "<a=b;c=d>"] [-Seconds 600]
#
# The build must know VICTORY_PAD_REPLAY (branch chainscan from 17113e5 on: chainscan-5, -6, -7 and later).
# It goes through run.ps1, so it waits its turn in the queue like any test (one game at a time).
param([Parameter(Mandatory, Position = 0)][string]$Label, [Parameter(Mandatory)][string]$Build, [string]$Extra = '', [int]$Seconds = 600)
$tools = $PSScriptRoot
$runs = Split-Path -Parent (Split-Path -Parent $tools)
if (-not (Test-Path "$runs\$Build\victory.exe")) { throw "no build folder '$Build' with a victory.exe under $runs" }
$seriesX = 'VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048'
$route = 'VICTORY_CHAIN_PRIORITY_SCAN=aside;VICTORY_KEYS=99999:W;VICTORY_KEYS_FRAME=999999-999999:W;VICTORY_PAD_REPLAY=E:/crash/victory-scarlett-5080-runs/fault-sites/routes/owner-city-1.pad'
$set = (Get-Content "$tools\settings-lead-sweep-base.txt" -Raw).Trim() + ';' + $seriesX + ';' + $route
if ($Extra) { $set += ';' + $Extra.Trim(';') }
Set-Location $tools
# As its own process: run.ps1 finds the tests that wait by their 'run.ps1 <label>' command lines, and so does the
# queue window; called inside this script the test was invisible to both and other engineers' tests went ahead of it.
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\run.ps1" $Label -Seconds $Seconds -Set $set -Saves bench-saves-city -Build $Build -ConsoleProfile series-x
