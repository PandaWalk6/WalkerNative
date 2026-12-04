#!/bin/bash
# tbench-build.sh (engineer TB1): branch tbench (the translation bench, VICTORY_TBENCH); diag build into tbench-<n>,
# then the unit tests of what changed. Start ONLY through safe-build.ps1:
#   powershell -File fault-sites\tools\safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/tbench-build.sh 1" -Who TB1
N=${1:?build number (tbench-<n>)}
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080-runs/target-tbench
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-tbench || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/tbench-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/tbench-build.log | head -90; grep -A8 "^warning" $L/tbench-build.log | head -40; tail -1 $L/tbench-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/tbench-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- list::thin:: > $L/tbench-test.log 2>&1
echo "tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/tbench-test.log | head -20
