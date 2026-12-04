#!/bin/bash
# (Engineer B1) build.sh <N> [test filter]: diag build of the split-big worktree (branch `split-big`) into a NEW folder
# bl-<N> (refuses an existing one), then, if a filter is given, the victory-gpu unit tests matching it. Start ONLY
# through ..\safe-build.ps1 (via ..\sl\slqueue.ps1). Pattern: ..\sl\build.sh (engineer S1).
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/split-big
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/bl
D=/e/crash/victory-scarlett-5080-runs/bl-$1
[ -e "$D" ] && { echo "$D exists: not overwritten"; exit 7; }
# First build: start from the line worktree's target folder (the same dependencies), copied, not shared.
[ -e "$T" ] || { cp -r /e/crash/victory-scarlett-5080/target/line "$T" && echo "target folder copied from target/line"; }
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-split || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD), $(git status --short | wc -l) changed files"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/build-$1.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/build-$1.log | head -80
grep -E "generated [0-9]+ warning" $O/build-$1.log
tail -1 $O/build-$1.log
[ $rc -ne 0 ] && exit $rc
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && cp $T/diag/victory.pdb $D/victory.pdb 2>/dev/null; sha256sum $D/victory.exe && echo "installed $D"
if [ -n "$2" ]; then
  start=$(date +%s)
  cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --features diagnostics --target-dir $T -- "$2" > $O/test-$1.log 2>&1
  rc=$?
  echo "tests '$2' rc=$rc took $(( $(date +%s) - start )) s"
  grep -E "^test |test result|panicked|^error" $O/test-$1.log | head -30
  grep -A12 "^error" $O/test-$1.log | head -60
  exit $rc
fi
exit 0
