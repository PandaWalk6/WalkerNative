#!/bin/bash
# pw-caches.sh (PW1): the snapshot pw-caches/gold of the shared bench cache, then one cache per planned run from it,
# all from the same state. Start ONLY through safe-build.ps1 (walks the translations). Read-only on the shared cache.
R=/e/crash/victory-scarlett-5080-runs
S=$R/fault-sites/tools/pw/pw-cache.sh
mkdir -p $R/pw-caches
bash $S $R/cache-async-study $R/pw-caches/gold || exit $?
for run in "$@"; do
  bash $S $R/pw-caches/gold $R/pw-caches/$run || exit $?
done
echo "pw-caches done: gold $*"
