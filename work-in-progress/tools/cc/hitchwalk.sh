#!/bin/bash
# engineer CC: walk a run's crit trace with long frames kept (through safe-build.ps1 only): hitchwalk.sh <label>
# -> serial-traces/<label>.hitch.txt (crittrace's summary + hitch.py's bins); the .bin is deleted when the walk worked.
L=$1
T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=/e/crash/victory-scarlett-5080-runs/serial-traces
cd $T || exit 2
date +"hitch walk start %H:%M:%S: $L"
python crittrace.py $L --skip 150 --max-ms 3000 --json $O/$L.walk.json > $O/$L.hitch.txt 2>&1
code=$?
if [ $code = 0 ] && [ -s $O/$L.walk.json ]; then
  python cc/hitch.py $O/$L.walk.json >> $O/$L.hitch.txt 2>&1
  rm -f $O/$L.bin
fi
date +"hitch walk end %H:%M:%S (exit $code)"
exit $code
