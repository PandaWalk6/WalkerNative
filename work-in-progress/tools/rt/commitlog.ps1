# Engineer RT1: the PC's commit during one bench run, for the lead's memory watch (2026-12-01: the 20:30 reset's leading
# candidate is the PC running out of commit). Waits for bench-<label> to appear, then every 15 s until its result.json
# is written (or 30 min): committed GB, commit limit GB, percent, the game's private bytes GB. Reads only.
#   powershell -File commitlog.ps1 -Label rt-s2a-prison
param([Parameter(Mandatory)][string]$Label)
$runs = 'E:\crash\victory-scarlett-5080-runs'
$out = Join-Path $PSScriptRoot "commit-$Label.csv"
$bench = Join-Path $runs "bench-$Label"
while (-not (Test-Path $bench)) { Start-Sleep 10 }
'time,committed_gb,limit_gb,percent,game_private_gb' | Set-Content -Path $out -Encoding ascii
$t0 = Get-Date
while (-not (Test-Path (Join-Path $bench 'result.json')) -and ((Get-Date) - $t0).TotalMinutes -lt 30) {
    try {
        $c = (Get-Counter '\Memory\Committed Bytes', '\Memory\Commit Limit' -ErrorAction Stop).CounterSamples
        $used = $c[0].CookedValue / 1GB; $limit = $c[1].CookedValue / 1GB
        $game = 0
        $gpid = Get-Content (Join-Path $bench 'game.pid') -ErrorAction SilentlyContinue
        if ($gpid) { $p = Get-Process -Id ([int]$gpid) -ErrorAction SilentlyContinue; if ($p) { $game = $p.PrivateMemorySize64 / 1GB } }
        ('{0:HH:mm:ss},{1:N2},{2:N2},{3:N1},{4:N2}' -f (Get-Date), $used, $limit, (100 * $used / $limit), $game) | Add-Content -Path $out -Encoding ascii
    } catch { }
    Start-Sleep 15
}
