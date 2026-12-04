#!/bin/bash
# pw-store34.sh (PW1): the two cache copies of the pw-store3 / pw-store4 pair, both from pw-caches/store-x as it is
# now (after pw-store2), so the pair starts from the same state. Start ONLY through safe-build.ps1 (walks the store).
R=/e/crash/victory-scarlett-5080-runs
S=$R/fault-sites/tools/pw/pw-cache.sh
for c in store3 store4; do
  bash $S $R/pw-caches/store-x $R/pw-caches/$c || exit $?
done
echo "pw-store34 done"
