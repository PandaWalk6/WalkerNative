#!/bin/bash
# whook-build.sh (engineer WH1): branch whook (the writer census and the title-side write hooks; from chainscan
# 10dc357); diag build into the given output folder (whook-1, whook-2, ...), then the unit tests of what this branch
# adds. Start ONLY through safe-build.ps1:
#   powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/wh/whook-build.sh whook-1" -Who WH1
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
OUT=${1:-whook-1}
T=E:/crash/victory-scarlett-5080-runs/target-whook
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/wh
mkdir -p $L
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-whook || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/$OUT-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/$OUT-build.log | head -90; grep -c "^warning" $L/$OUT-build.log; tail -1 $L/$OUT-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/$OUT; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- wcensus:: whook:: whook_stubs:: titlewrite:: ledger::cachedw:: > $L/$OUT-test.log 2>&1
echo "tests rc=$?"; grep -E "^test |^test result|FAILED|panicked|^error" $L/$OUT-test.log | head -40
