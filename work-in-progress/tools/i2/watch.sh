#!/bin/bash
# (Engineer I2) one line when an int-* run starts or ends (result.json appears). Stops after 28 minutes.
R=/e/crash/victory-scarlett-5080-runs
S=/c/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/i2/seen.txt
touch $S
end=$((SECONDS + 1680))
while [ $SECONDS -lt $end ]; do
  for d in $R/bench-int-*; do
    [ -d "$d" ] || continue
    n=$(basename $d)
    if ! grep -qx "start $n" $S; then echo "start $n" >> $S; echo "$(date +%T) started $n"; fi
    if [ -f $d/result.json ] && ! grep -qx "done $n" $S; then
      echo "done $n" >> $S
      echo "$(date +%T) done $n: $(tr -d '\r\n ' < $d/result.json | grep -o '"complete":[a-z]*\|"game_exit_code":[-0-9]*\|"frame_ms":[0-9.]*' | tr '\n' ' ')"
    fi
  done
  sleep 20
done
