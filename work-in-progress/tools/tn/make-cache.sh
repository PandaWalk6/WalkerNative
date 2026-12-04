#!/bin/bash
# tn/make-cache.sh (engineer TN1): TN1's own cache folder, a hard-linked copy of the shared bench cache made by PB's
# make-cache.sh (read-only on the source; files replaced by rename in TN1's folder leave the shared ones as they were),
# so =1 translations and pipelines of TN1's runs never land in cache-async-study. Start ONLY through safe-build.ps1.
set -e
D=/e/crash/victory-scarlett-5080-runs/tnative-cache
bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/pb/make-cache.sh "$D"
date '+%F %T made' > /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tn/cache-ready.txt
