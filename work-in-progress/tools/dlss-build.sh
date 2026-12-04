#!/bin/bash
# dlss-build.sh (engineer DL1, from chainscan7-build.sh): branch dlss (VICTORY_DLSS); diag build into dlss-<N>, then
# the unit tests of what DL1 wrote. Start ONLY through safe-build.ps1:
#   powershell -File fault-sites\tools\safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/dlss-build.sh <N>" -Who DL1
N=${1:?build number}
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
# A target folder of DL1's own (2026-12-04): in the shared target/all, cargo names every worktree's copy of a
# workspace crate alike (its path relative to the workspace root), so another engineer's later build of the same
# crate replaced mine and was taken as fresh: dlss-2's first build linked a victory-loader without upscaler_sites.
T=E:/crash/victory-scarlett-5080-runs/target-dlss
L=/e/crash/victory-scarlett-5080-runs/fault-sites/tools
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-dlss || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/dlss-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 -E "^(error|warning: unused)" $L/dlss-build.log | head -120; tail -1 $L/dlss-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/dlss-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- dlss:: list::thin:: > $L/dlss-test.log 2>&1
echo "gpu tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/dlss-test.log | head -20
cargo +1.98.1 test --offline --locked --profile diag -p victory-hle --features diagnostics --target-dir $T --lib -- fidelityfx:: > $L/dlss-test-hle.log 2>&1
echo "hle tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/dlss-test-hle.log | head -20
# The Series X places against the retail executable (read only).
VICTORY_TEST_TITLE_IMAGE='E:\crash\game\game_scarlett_master.exe' cargo +1.98.1 test --offline --locked --profile diag -p victory-loader --target-dir $T --lib -- upscaler_sites:: > $L/dlss-test-loader.log 2>&1
echo "loader tests rc=$?"; grep -E "^test |^test result|FAILED|panicked|^error" $L/dlss-test-loader.log | head -20
