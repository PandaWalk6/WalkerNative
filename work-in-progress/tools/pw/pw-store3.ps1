# pw-store3.ps1 (PW1): the play candidate's acceptance run pw-store3-x-city (lead, 2026-12-04): pwait-9, cache copy
# store3, STORE + GATE=all, old waits (no safety net), no unseen list, van pictures and late-route pictures.
$pw = 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\pw'
$more = (Get-Content -Raw "$pw\store3-more.txt").Trim()
& powershell -NoProfile -ExecutionPolicy Bypass -File "$pw\pw-run.ps1" pw-store3-x-city pwait-9 $more -CacheName store3
