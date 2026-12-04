# busy-outside.ps1 (engineer TB1): what keeps the processors busy outside the game, by process, protected ones
# (System, Defender, csrss ...) included: two samples of the '% Processor Time' counter of every process, $Seconds
# apart, plus the machine's total from GetSystemTimes. Light (one counter query); prints the top processes in cores.
#   powershell -File busy-outside.ps1 [-Seconds 5]
param([int]$Seconds = 5)
$c = Get-Counter -Counter '\Process(*)\% Processor Time', '\Processor(_Total)\% Processor Time', '\Processor(_Total)\% DPC Time', '\Processor(_Total)\% Interrupt Time' -SampleInterval $Seconds -MaxSamples 1
$n = [Environment]::ProcessorCount
$rows = $c.CounterSamples | Where-Object { $_.Path -like '*\process(*' -and $_.InstanceName -notin @('_total', 'idle') } |
    ForEach-Object { [pscustomobject]@{ Process = $_.InstanceName; Cores = [math]::Round($_.CookedValue / 100, 2) } } |
    Sort-Object Cores -Descending | Select-Object -First 15
$tot = ($c.CounterSamples | Where-Object { $_.Path -like '*processor(_total)\% processor time' }).CookedValue
$dpc = ($c.CounterSamples | Where-Object { $_.Path -like '*processor(_total)\% dpc time' }).CookedValue
$int = ($c.CounterSamples | Where-Object { $_.Path -like '*processor(_total)\% interrupt time' }).CookedValue
"{0:yyyy-MM-dd HH:mm:ss}  machine busy {1:N2} cores of {2}; DPC {3:N2} cores, interrupts {4:N2} cores; game running: {5}" -f (Get-Date), ($tot * $n / 100), $n, ($dpc * $n / 100), ($int * $n / 100), [bool](Get-Process victory -ErrorAction SilentlyContinue)
$rows | Format-Table -AutoSize | Out-String -Width 200
