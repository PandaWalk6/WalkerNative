#!/bin/bash
# (Engineer F) freeze-2: freeze-sites with the list buffer pool (VICTORY_LIST_BUFFER_POOL, default off). Diag build,
# installed to freeze-2, then the pool's unit tests. Start ONLY through fault-sites\tools\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-freeze || exit 9
T=E:/crash/victory-scarlett-5080/target/freeze
F=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/f
L=$F/build2.log
echo "build start $(date +%T) at $(git log --oneline -1) ($(git status --short | wc -l) changed files)" > $L
git status --short >> $L
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T >> $L 2>&1
code=$?
echo "diag exit $code at $(date +%T)" >> $L
if [ "$code" = 0 ]; then
  d=/e/crash/victory-scarlett-5080-runs/freeze-2
  mkdir -p $d && cp $T/diag/victory.exe $T/diag/victory.pdb $d/ && echo "installed $d $(date +%T): $(sha256sum $d/victory.exe | cut -c1-16)" >> $L
fi
cargo +1.98.1 test --offline --locked -p victory-gpu --features diagnostics --target-dir $T --lib listpool::tests >> $L 2>&1
echo "tests exit $? at $(date +%T)" >> $L
exit $code
