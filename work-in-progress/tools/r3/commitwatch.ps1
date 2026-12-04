# commitwatch.ps1 : whenever the game exits, one commit sample (2 s later, if no game started meanwhile), named after
# the newest bench folder. Light: one process query a second. (Engineer R3, the driver-commit watch.)
$commit = Join-Path $PSScriptRoot 'commit.ps1'
$was = $false
while ($true) {
    $now = [bool](Get-Process victory -ErrorAction SilentlyContinue)
    if ($was -and -not $now) {
        Start-Sleep -Milliseconds 2000
        if (-not (Get-Process victory -ErrorAction SilentlyContinue)) {
            $last = Get-ChildItem 'E:\crash\victory-scarlett-5080-runs' -Directory -Filter 'bench-*' | Sort-Object CreationTime -Descending | Select-Object -First 1
            & powershell -NoProfile -File $commit ('after the game exited: ' + $last.Name) | Out-Null
        }
    }
    $was = $now
    Start-Sleep -Seconds 1
}
