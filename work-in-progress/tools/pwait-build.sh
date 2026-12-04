#!/bin/bash
# pwait-build.sh (PW1): branch pwait (chainscan + the pipeline-wait switches and their diagnostics); diag build into
# the folder named by $1 (pwait-1, pwait-2, ...), then the unit tests of pipeline::make.
# Start ONLY through safe-build.ps1:  safe-build.ps1 "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/pwait-build.sh pwait-1" -Who PW1
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
OUT=${1:?output folder, e.g. pwait-1}
T=E:/crash/victory-scarlett-5080-runs/target-pwait  # own folder (BUILD-FOLDERS.txt); pwait-1 and pwait-2 were built in target/all
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-pwait || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > ../fault-sites/tools/pwait-build.log 2>&1
rc=$?; echo "build rc=$rc"; grep -B2 -A16 "^error" ../fault-sites/tools/pwait-build.log | head -90; grep -A8 "^warning" ../fault-sites/tools/pwait-build.log | grep -B3 -A5 "make.rs\|pipeline.rs\|capture.rs\|library.rs\|pipeline/host.rs\|gameinput.rs" | head -60; tail -1 ../fault-sites/tools/pwait-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/$OUT; [ -e $D/victory.exe ] && { echo "$D/victory.exe exists: not overwritten"; exit 4; }
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- pipeline::make:: pipeline::library:: descriptor::host::tests::a_bake_pass descriptor::host::tests::the_texture_queue descriptor::host::tests::slots_held > ../fault-sites/tools/pwait-test.log 2>&1
echo "tests rc=$?"; grep -E "^test |^test result|FAILED|panicked|^error" ../fault-sites/tools/pwait-test.log | head -60
