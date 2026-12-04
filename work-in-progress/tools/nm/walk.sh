#!/bin/bash
# walk.sh (engineer NM1): the critical-path walk of a VICTORY_CRIT_TRACE file (and, if it carries VICTORY_REFCLASS events,
# the class walk), into fault-sites/tools/nm/out/. Heavy (the trace is loaded whole): start ONLY through safe-build.ps1.
#   bash walk.sh <trace label> <skip seconds> [class]
L=$1; S=${2:-90}; T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=$T/nm/out; mkdir -p $O
cd $T || exit 9
echo "walk $L skip $S at $(date +%T)"
python crittrace.py $L --skip $S --json $O/$L.crit.json > $O/$L.crit.txt 2>&1
echo "crittrace rc=$? at $(date +%T)"
if [ "$3" = "class" ]; then
  python crit_refclass.py $L --skip $S --json $O/$L.refclass.json > $O/$L.refclass.txt 2>&1
  echo "crit_refclass rc=$? at $(date +%T)"
fi
python nm/stages.py $O/$L.crit.json > $O/$L.stages.txt 2>&1
echo "stages rc=$? at $(date +%T)"
