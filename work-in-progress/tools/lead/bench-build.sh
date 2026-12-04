#!/bin/bash
# bench-build.sh <N> (lead): diag build of the sections worktree (branch bench-build) installed to bench-N, then the
# BCPack decoder tests. Start ONLY through ..\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/sections
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/lead
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-sections || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD)"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/bench-build.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/bench-build.log | head -60
tail -1 $O/bench-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/bench-build-$1
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
cargo +1.98.1 test --offline --locked --profile diag -p victory-formats --target-dir $T bcpack > $O/bench-test.log 2>&1
rc=$?
echo "bcpack tests rc=$rc"
grep -E "test result|FAILED|panicked" $O/bench-test.log | head -6
exit $rc
