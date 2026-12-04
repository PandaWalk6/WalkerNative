# Runs a heavy local job (compile, trace analysis) in the game slot: takes the bench mutex like a game run, so no
# timing run is in the game while it works, then gives it back. Usage: powershell -File quiet.ps1 "<bash command>"
param([string]$Job)
$mutex = New-Object System.Threading.Mutex($false, 'victory-bench-lock')
try { [void]$mutex.WaitOne() } catch [System.Threading.AbandonedMutexException] { }
while (Get-Process victory -ErrorAction SilentlyContinue) { Start-Sleep 5 }
Write-Host "$(Get-Date -Format HH:mm:ss) slot taken for: $Job"
& 'C:\Program Files\Git\bin\bash.exe' -lc $Job
Write-Host "$(Get-Date -Format HH:mm:ss) slot given back"
$mutex.ReleaseMutex()
