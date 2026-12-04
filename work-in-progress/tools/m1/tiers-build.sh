#!/bin/bash
# tiers-build.sh <N> (M1): diag build of branch `tiers` (worktree candidate-5080-tiers) installed to tiers-N, then the
# translating threads' unit tests. Pattern of ..\i5\all-build.sh. Start ONLY through ..\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/tiers
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/m1
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-tiers || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/tiers-build.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/tiers-build.log | head -60
grep -B2 -A8 "^warning" $O/tiers-build.log | grep -E "thin.rs|chainprio.rs" | head -10
tail -1 $O/tiers-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/tiers-$1
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- list::thin:: chainprio > $O/tiers-test-gpu.log 2>&1
trc=$?
echo "victory-gpu thin + chainprio tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/tiers-test-gpu.log | head -6
exit $trc
