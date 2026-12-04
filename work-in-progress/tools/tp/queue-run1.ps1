# queue-run1.ps1 (engineer TP1): once build tprof-1 is made (its safe-build output says finished with exit code 0 and
# the exe is there), queues tp-prof1-x-city on the owner's moving route (Series X city, 420 s) and, as its one defined
# load, the translating threads' sampler (tp\prof-during-tp.ps1, 240-330 s after the bench began).
$tools = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools'
$out = "$tools\tprof-safe-build-1.out"
while (-not (Select-String -Path $out -Pattern 'finished .* exit code' -Quiet -ErrorAction SilentlyContinue)) { Start-Sleep 20 }
if (-not (Select-String -Path $out -Pattern 'exit code 0' -Quiet) -or -not (Test-Path 'E:\crash\victory-scarlett-5080-runs\tprof-1\victory.exe')) {
    Write-Host "queue-run1: the build failed; nothing queued"; exit 3
}
$label = 'tp-prof1-x-city'
$extra = "VICTORY_TPROF=1;VICTORY_CRIT_TRACE=E:/crash/victory-scarlett-5080-runs/serial-traces/$label.bin;VICTORY_CRIT_PIECES=250"
$job = "powershell -NoProfile -ExecutionPolicy Bypass -File $tools\tp\prof-during-tp.ps1 -Label $label -After 240 -Seconds 90 -Out $tools\tp\prof-tp1.json"
Start-Process powershell -WindowStyle Hidden -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$tools\safe-build.ps1", '-Shell', 'powershell', '-BesideLabel', $label, '-Who', 'TP1', ('"' + $job + '"')) -RedirectStandardOutput "$tools\tp\sampler-tp1.out"
Write-Host ("queue-run1: {0:HH:mm:ss} queueing {1}" -f (Get-Date), $label)
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\route-run.ps1" $label -Build tprof-1 -Seconds 420 -Extra $extra
