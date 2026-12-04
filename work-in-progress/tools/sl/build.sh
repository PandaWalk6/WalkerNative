#!/bin/bash
# (Engineer S1) build.sh <N> [test filter]: diag build of the line worktree (branch `line`) into a NEW folder line-<N>
# (refuses an existing one), then, if a filter is given, the victory-gpu unit tests matching it. Start ONLY through
# ..\safe-build.ps1 (via slqueue.ps1). Pattern: tools\lead\bench-build.sh.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/line
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/sl
D=/e/crash/victory-scarlett-5080-runs/line-$1
[ -e "$D" ] && { echo "$D exists: not overwritten"; exit 7; }
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-line || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD), $(git status --short | wc -l) changed files"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/build-$1.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/build-$1.log | head -60
grep -E "generated [0-9]+ warning" $O/build-$1.log
tail -1 $O/build-$1.log
[ $rc -ne 0 ] && exit $rc
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && cp $T/diag/victory.pdb $D/victory.pdb 2>/dev/null; sha256sum $D/victory.exe && echo "installed $D"
if [ -n "$2" ]; then
  start=$(date +%s)
  cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --lib --features diagnostics --target-dir $T -- "$2" > $O/test-$1.log 2>&1
  rc=$?
  echo "tests '$2' rc=$rc took $(( $(date +%s) - start )) s"
  grep -E "^test |test result|panicked|^error" $O/test-$1.log | head -20
  exit $rc
fi
exit 0
