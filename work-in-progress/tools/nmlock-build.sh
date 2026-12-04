#!/bin/bash
# (2026-12-04 10:40) Own target folder (BUILD-FOLDERS.txt): target-nmlock.
# nmlock-build.sh (engineer NM1): branch nmlock (the mapping lock: texture readbacks ranged; from chainscan 5833344); diag build into the
# given output folder (nmlock-1, ...), then the unit tests of what this branch adds. Start ONLY through
# safe-build.ps1:   powershell -File safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/nmlock-build.sh nmlock-1" -Who NM1
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
OUT=${1:-nmlock-1}
T=E:/crash/victory-scarlett-5080-runs/target-nmlock
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/nm
mkdir -p $L
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-nmlock || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/$OUT-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/$OUT-build.log | head -90; tail -1 $L/$OUT-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/$OUT; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- nmlock texback mapping_tests > $L/$OUT-test.log 2>&1
echo "tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/$OUT-test.log | head -20
