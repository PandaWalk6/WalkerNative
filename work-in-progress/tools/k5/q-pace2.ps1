$env:NO_COLOR = '1'
$set = [IO.File]::ReadAllText('E:\crash\victory-scarlett-5080-runs\fault-sites\tools\k5\pace2-set.txt')
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 pl-pace-2 420 "$set" -Build planes-4 -Saves bench-saves -ConsoleProfile series-s -Who "WARPED PLANES paced 12 fps, doorway window 2000-3600 - PICTURE FIXES - engineer K5" *> E:\crash\victory-scarlett-5080-runs\fault-sites\tools\k5\pl-pace-2.queue.log
