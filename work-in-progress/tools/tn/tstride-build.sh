#!/bin/bash
# tn/tstride-build.sh (engineer TN1, 2026-12-04): branch tstride (chainscan 5833344 + VICTORY_STRIDES_ON_CARD: the
# tables of element strides by view heap slot in card memory the CPU maps); diag build into tstride-N (N = $1,
# default 1) in its own target folder, then the unit tests of the change. Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
N=${1:-1}
T=E:/crash/victory-scarlett-5080-runs/target-tstride   # (lead, 2026-12-04: one target folder per branch)
L=../fault-sites/tools/tn
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-tstride || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/tstride-$N-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/tstride-$N-build.log | head -90; grep -E "^warning: unused|^warning: .*never" $L/tstride-$N-build.log | head; tail -1 $L/tstride-$N-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/tstride-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- descriptor::host::tests::strides_on_card > $L/tstride-$N-test.log 2>&1
echo "gpu tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/tstride-$N-test.log | head -20
