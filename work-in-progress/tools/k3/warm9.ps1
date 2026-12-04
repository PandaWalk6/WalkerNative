# K3: translate every shader of the title with planes-9 into the bench cache, under the env of a given run
# (its env.txt), so planes-9's runs do not start cold. powershell -File warm9.ps1 <label-of-env> [<build>]
param([string]$EnvOf = 'pl-wat-base-1', [string]$Build = 'planes-9', [string]$Extra = '')
$env:NO_COLOR = '1'
Get-Content "E:\crash\victory-scarlett-5080-runs\bench-$EnvOf\env.txt" | ForEach-Object {
    $i = $_.IndexOf('='); if ($i -gt 0) { Set-Item -Path ("Env:" + $_.Substring(0, $i)) -Value $_.Substring($i + 1) } }
foreach ($kv in ($Extra -split ';' | Where-Object { $_ })) { $i = $kv.IndexOf('='); Set-Item -Path ("Env:" + $kv.Substring(0, $i)) -Value $kv.Substring($i + 1) }
Remove-Item Env:VICTORY_CAPTURE -ErrorAction SilentlyContinue; Remove-Item Env:VICTORY_CAPTURE_FRAMES -ErrorAction SilentlyContinue
$t = Get-Date
& "E:\crash\victory-scarlett-5080-runs\$Build\victory.exe" shaders E:\crash\game\shaders.rpf
"warm exit $LASTEXITCODE in $([int]((Get-Date) - $t).TotalSeconds) s"
