#!/bin/bash
# engineer CC: crit_ab walks of several runs at once (through safe-build.ps1 only): walks.sh <label> [<label> ...]
# Each writes serial-traces/<label>.crit_ab.txt; the trace .bin and .ab.json are deleted afterwards.
T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=/e/crash/victory-scarlett-5080-runs/serial-traces
cd $T || exit 2
date +"walks start %H:%M:%S: $*"
for L in "$@"; do
  ( python crit_ab.py $L --skip 120 > $O/$L.crit_ab.txt 2>&1; echo "$L crit_ab exit $? at $(date +%H:%M:%S)";
    if [ -s $O/$L.crit_ab.txt ] && grep -q "paired d" $O/$L.crit_ab.txt; then rm -f $O/$L.bin $O/$L.ab.json; fi ) &
done
wait
date +"walks end %H:%M:%S"
