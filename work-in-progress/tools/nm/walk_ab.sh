#!/bin/bash
# walk_ab.sh (engineer NM1): a two-switch same-run A/B with the crit trace on: per phase, the frame and the path's
# parts fitted on both bits (crit_fit2.py), into fault-sites/tools/nm/out/. Heavy: start ONLY through safe-build.ps1.
#   bash walk_ab.sh <label> [skip seconds]
L=$1; S=${2:-90}; T=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
O=$T/nm/out; mkdir -p $O
cd $T || exit 9
echo "walk_ab $L skip $S at $(date +%T)"
python crit_fit2.py $L --skip $S > $O/$L.fit2.txt 2>&1
echo "crit_fit2 rc=$? at $(date +%T)"
python nm/stages.py /e/crash/victory-scarlett-5080-runs/serial-traces/$L.rows.json > $O/$L.stages.txt 2>&1
for b in 0 1 2 3; do python nm/stages.py /e/crash/victory-scarlett-5080-runs/serial-traces/$L.rows.json --bits $b --top 25 > $O/$L.stages.bits$b.txt 2>&1; done
echo "stages rc=$? at $(date +%T)"
