#!/bin/bash
# (Engineer F, creates in play) diag build of candidate-5080-freeze (branch freeze-sites); "build.sh <N>" installs into
# freeze-<N>, makes the warm cache pipes-caches/fz-<N> (hard-linked copy of the shared cache, PB's make-cache.sh) if
# missing, and checks the offline symbol reader on the new pdb. Start ONLY through fault-sites\tools\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-freeze || exit 9
T=E:/crash/victory-scarlett-5080/target/freeze
F=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/f
L=$F/build-$1.log
echo "build start $(date +%T) at $(git log --oneline -1) ($(git status --short | wc -l) changed files)" > $L
git status --short >> $L
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T >> $L 2>&1
code=$?
echo "diag exit $code at $(date +%T)" >> $L
if [ "$code" = 0 ] && [ -n "$1" ]; then
  d=/e/crash/victory-scarlett-5080-runs/freeze-$1
  mkdir -p $d && cp $T/diag/victory.exe $T/diag/victory.pdb $d/ && echo "installed $d $(date +%T): $(sha256sum $d/victory.exe | cut -c1-16)" >> $L
  c=/e/crash/victory-scarlett-5080-runs/pipes-caches/fz-$1
  [ -e $c ] || bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/pb/make-cache.sh $c >> $L 2>&1
  echo "cache $c: exit $? at $(date +%T)" >> $L
  python $F/sites.py selftest freeze-$1 >> $L 2>&1
  echo "selftest exit $? at $(date +%T)" >> $L
fi
exit $code
