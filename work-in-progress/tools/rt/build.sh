#!/bin/bash
# rt/build.sh <N> (engineer RT1): diag build of the rays worktree (branch rays) installed to rays-<N> (a NEW folder:
# refuses one that exists), then the unit tests of the rays work. After tools\lead\bench-build.sh.
# Start ONLY through ..\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/rays
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/rt
D=/e/crash/victory-scarlett-5080-runs/rays-$1
[ -z "$1" ] && { echo "usage: build.sh <N>"; exit 2; }
[ -e "$D" ] && { echo "$D exists: not touched"; exit 3; }
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-rays || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD), dirty: $(git status --porcelain | wc -l) files"
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/build-$1.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/build-$1.log | head -60
tail -1 $O/build-$1.log
[ $rc -ne 0 ] && exit $rc
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
git rev-parse HEAD > $D/commit.txt
start=$(date +%s)
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- wcinplace::tests rays::tests memory::tests bvhcalls::tests hwrt:: > $O/test-$1.log 2>&1
rc1=$?
cargo +1.98.1 test --offline --locked --profile diag -p victory --features diagnostics --target-dir $T -- warm::tests > $O/test-$1-app.log 2>&1
rc2=$?
# (RT3, step 1c) Our ray-query DXIL: validator, pipeline, a trace on the card; the title's shadow program lifted
# (its container stays in rays-caches, never in the tree). --nocapture: the tests say what they skipped.
VICTORY_RT3_LIFT_CONTAINER=E:/crash/victory-scarlett-5080-runs/rays-caches/rt3-containers/0873f80dd84a3c5c.bin \
cargo +1.98.1 test --offline --locked --profile diag -p victory-shader --target-dir $T --lib -- rayquery_tests --nocapture > $O/test-$1-shader.log 2>&1
rc3=$?
echo "tests rc=$rc1/$rc2/$rc3 took $(( $(date +%s) - start )) s"
grep -hE "test result|FAILED|panicked|^error|rayquery:" $O/test-$1.log $O/test-$1-app.log $O/test-$1-shader.log | head -20
exit $(( rc1 | rc2 | rc3 ))
