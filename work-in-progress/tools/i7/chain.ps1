# (I7) the lead's runs for I7, one after the other, each through i5\go.ps1 (run.ps1); output tools\i7\run-<label>.out,
# a line "DONE <label> exit <n>" in tools\i7\chain.log after each. No builds.
param([string[]]$Only)
$t = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$who = 'engineer I7 (integration)'
$runs = @(
  @('all-bx-ow', 600, 'bx-ow-c960.set', 'bench-saves-mandy', 'series-x', $false),
  @('all-tx-ctl-city-960', 600, 'tx-ctl-city-960.set', 'bench-saves-city', 'series-x', $false),
  @('all-t-off1-s-ow', 600, 't-off.set', 'bench-saves-mandy', 'series-s', $true),
  @('all-t-on1-s-ow', 600, 't-on.set', 'bench-saves-mandy', 'series-s', $true),
  @('all-t-off1-s-prison', 300, 't-off.set', 'bench-saves', 'series-s', $true),
  @('all-t-on1-s-prison', 300, 't-on.set', 'bench-saves', 'series-s', $true)
)
foreach ($r in $runs) {
  if ($Only -and ($Only -notcontains $r[0])) { continue }
  $out = "$t\i7\run-$($r[0]).out"
  Add-Content "$t\i7\chain.log" ("START {0} {1}" -f $r[0], (Get-Date -Format s))
  $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$t\i5\go.ps1", $r[0], $r[1], $r[2], $r[3], '-Console', $r[4], '-Build', 'all-1', '-Who', $who)
  if ($r[5]) { $a += '-Machine' }
  & powershell @a *> $out
  Add-Content "$t\i7\chain.log" ("DONE {0} exit {1} {2}" -f $r[0], $LASTEXITCODE, (Get-Date -Format s))
}
