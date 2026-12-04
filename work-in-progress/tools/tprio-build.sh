#!/bin/bash
# tprio-build.sh (PR1): branch tprio (chainscan + VICTORY_TITLE_PRIORITY_MAX); diag build
# into tprio-1, then the unit tests of the cap. Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/all
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-tprio || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/tprio-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" ../fault-sites/tools/tprio-build.log | head -90; tail -1 ../fault-sites/tools/tprio-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/tprio-1; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-hle --features diagnostics --target-dir $T --lib -- titleprio:: no_title_thread_waits > ../fault-sites/tools/tprio-test.log 2>&1
echo "tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" ../fault-sites/tools/tprio-test.log | head -20