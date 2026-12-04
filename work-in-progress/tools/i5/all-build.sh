#!/bin/bash
# all-build.sh <N> (I5): diag build of branch `all` (worktree candidate-5080-all) installed to all-N, then the unit
# tests the merged branches carry (BCPack, pipelines/store, line's queue order, warm --store). Pattern of
# ..\lead\bench-build.sh. Start ONLY through ..\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/all
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/i5
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-all || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/all-build.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/all-build.log | head -60
grep -c "^warning" $O/all-build.log
tail -1 $O/all-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/all-$1
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
trc=0
cargo +1.98.1 test --offline --locked --profile diag -p victory-formats --target-dir $T bcpack > $O/all-test-formats.log 2>&1 || trc=1
echo "victory-formats bcpack tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/all-test-formats.log | head -6
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- pipeline:: list::thin:: > $O/all-test-gpu.log 2>&1 || trc=$((trc+2))
echo "victory-gpu pipeline+thin tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/all-test-gpu.log | head -6
cargo +1.98.1 test --offline --locked --profile diag -p victory --features diagnostics --target-dir $T -- warm:: > $O/all-test-victory.log 2>&1 || trc=$((trc+4))
echo "victory warm tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/all-test-victory.log | head -6
exit $trc
