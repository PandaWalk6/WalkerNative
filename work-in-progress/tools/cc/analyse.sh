#!/bin/bash
# engineer CC: the trace walks of one run (through safe-build.ps1 only): analyse.sh <label> [skip-s] [refclass]
# Writes serial-traces/<label>.crit_ab.txt (and .refclass0.txt with "refclass"), then deletes the trace .bin.
L=$1; S=${2:-120}
T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=/e/crash/victory-scarlett-5080-runs/serial-traces
cd $T || exit 2
date +"analyse $L start %H:%M:%S"
python crit_ab.py $L --skip $S > $O/$L.crit_ab.txt 2>&1; echo "crit_ab exit $?"
if [ "$3" = refclass ]; then
  python crit_refclass.py $L --skip $S --frames 400 --bits 0 > $O/$L.refclass0.txt 2>&1; echo "refclass exit $?"
fi
date +"analyse $L end %H:%M:%S"
