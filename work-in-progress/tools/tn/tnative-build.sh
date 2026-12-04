#!/bin/bash
# tn/tnative-build.sh (engineer TN1, 2026-12-03): branch tnative (chainscan + VICTORY_BIND_NATIVE following VICTORY_AB:
# both forms of each shader with table root CBVs and both host pipelines, chosen per list; VICTORY_CAPTURE_AB);
# diag build into tnative-N (N = $1, default 1), then the unit tests of the change. Start ONLY through safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
N=${1:-1}
T=E:/crash/victory-scarlett-5080-runs/target-tnative   # (lead, 2026-12-04: one target folder per branch, BUILD-FOLDERS.txt)
L=../fault-sites/tools/tn
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-tnative || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $L/tnative-$N-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" $L/tnative-$N-build.log | head -90; grep -E "^warning: unused|^warning: .*never" $L/tnative-$N-build.log | head; tail -1 $L/tnative-$N-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/tnative-$N; mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- ab:: pipeline:: shader_cache:: draw::round22_keep_tests:: draw::mirror_census:: descriptor::tests::records_straddle tprof:: > $L/tnative-$N-test.log 2>&1
echo "gpu tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/tnative-$N-test.log | head -20
cargo +1.98.1 test --offline --locked --profile diag -p victory-shader --target-dir $T --lib -- emit::bind_native_off_tests:: > $L/tnative-$N-test-shader.log 2>&1
echo "shader tests rc=$?"; grep -E "^test result|FAILED|panicked|^error" $L/tnative-$N-test-shader.log | head -20
