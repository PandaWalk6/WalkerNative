#!/bin/bash
# ntex-build2.sh (engineer NT1, 2026-12-04; own target folder per fault-sites\tools\BUILD-FOLDERS.txt): branch ntex (chainscan + VICTORY_TEX_MAP counters + VICTORY_TEX_KNOWN);
# diag build into ntex-N (N = $1, default 1), then the unit tests of the change. Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
N=${1:-1}
T=E:/crash/victory-scarlett-5080-runs/target-ntex
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/nt
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-ntex || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/ntex-build-$N.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/ntex-build-$N.log | head -90; grep -A8 "^warning" $L/ntex-build-$N.log | grep -B3 -A5 "texmap.rs\|texknown.rs\|texture.rs\|draw.rs\|descriptor.host.rs\|textold.rs\|ahead.rs\|src.host.rs\|pages.rs" | head -60; tail -1 $L/ntex-build-$N.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/ntex-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- texmap:: texknown:: descriptor::host:: texture::ahead:: textold:: pool::pages:: host::round22_tests:: > $L/ntex-test-$N.log 2>&1
echo "tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/ntex-test-$N.log | head -30
