#!/bin/bash
# walk.sh <label> <skip seconds> (engineer U1): the trace walks of a census run, to serial-traces\<label>.*.txt.
# Heavy (Python over a multi-GB trace): start ONLY through ..\safe-build.ps1.
L=$1; S=${2:-120}
T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=/e/crash/victory-scarlett-5080-runs/serial-traces
cd $T || exit 9
python crit_refclass.py $L --skip $S --frames 600 --json $O/$L.refclass.json > $O/$L.refclass.txt 2>&1; echo "refclass rc=$?"
python crittrace.py $L --skip $S --json $O/$L.crit.json > $O/$L.crit.txt 2>&1; echo "crittrace rc=$?"
ls -la $O/$L.*
