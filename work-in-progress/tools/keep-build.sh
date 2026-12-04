#!/bin/bash
# keep-build.sh (engineer M1, 2026-12-03): branch keep (chainscan + the room rule's picks counters and
# VICTORY_KEEP_AGAIN, default off); diag build into keep-N (N = $1, default 1), then the unit tests of the change.
# Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
N=${1:-1}
T=E:/crash/victory-scarlett-5080-runs/target-keep
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-keep || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/keep-build-$N.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" ../fault-sites/tools/keep-build-$N.log | head -90; tail -1 ../fault-sites/tools/keep-build-$N.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/keep-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- resource::keep_tests:: host::batch::keep_marks host::batch::textures_are_kept pool::tests::place_under_the_cap pool::tests::packed_pieces pool::tests::past_the_cap > ../fault-sites/tools/keep-test-$N.log 2>&1
echo "tests rc=$?"; grep -E "^test |^test result|FAILED|panicked|^error" ../fault-sites/tools/keep-test-$N.log | head -30
