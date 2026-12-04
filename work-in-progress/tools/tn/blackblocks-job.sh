#!/bin/bash
# tn/blackblocks-job.sh (engineer TN1): the black-block count over every route capture set (heavy: ~600 images). Start
# ONLY through safe-build.ps1.
cd /e/crash/victory-scarlett-5080-runs || exit 9
python fault-sites/tools/tn/blackblocks.py --sheet fault-sites/tools/tn/blackblocks-hits.png > fault-sites/tools/tn/blackblocks.txt 2>&1
echo "rc=$?"
