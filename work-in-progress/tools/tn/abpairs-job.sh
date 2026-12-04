#!/bin/bash
# tn/abpairs-job.sh <label> (engineer TN1): abpairs.py over a run's flip-capture pairs (image work: ~100-150 PNGs).
# Start ONLY through safe-build.ps1.
cd /e/crash/victory-scarlett-5080-runs || exit 9
python fault-sites/tools/tn/abpairs.py "$1" > "fault-sites/tools/tn/abpairs-$1.txt" 2>&1
echo "rc=$?"
