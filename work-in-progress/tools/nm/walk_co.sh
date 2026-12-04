#!/bin/bash
# walk_co.sh (engineer NM1): a one-switch same-run A/B with the crit trace on: crit_ab.py (frame, path groups and stages,
# paired phases), into fault-sites/tools/nm/out/. Heavy: start ONLY through safe-build.ps1.
#   bash walk_co.sh <label> [skip seconds]
L=$1; S=${2:-90}; T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=$T/nm/out; mkdir -p $O
cd $T || exit 9
echo "walk_co $L skip $S at $(date +%T)"
python crit_ab.py $L --skip $S > $O/$L.ab.txt 2>&1
echo "crit_ab rc=$? at $(date +%T)"
