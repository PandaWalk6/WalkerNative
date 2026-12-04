#!/bin/bash
# all2-build.sh <N> (I6): diag build of branch `all2` (worktree candidate-5080-all2) installed to all2-N, then the
# unit tests of the merged branches (I5's set: BCPack, pipelines, thin line, warm --store; tex-told: textold,
# texture, inplace, watch, lockmeter, capture, dstorage, xmem; freeze-sites: listpool, hangwatch). Pattern of
# ..\i5\all-build.sh with its own target dir. Start ONLY through ..\safe-build.ps1.
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/all2
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/i6
W=${WT:-candidate-5080-all2}
cd /e/crash/victory-scarlett-5080-runs/$W || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
P=${PFX:-all2}
start=$(date +%s)
cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir $T > $O/$P-build.log 2>&1
rc=$?
echo "build rc=$rc took $(( $(date +%s) - start )) s"
grep -A14 "^error" $O/$P-build.log | head -60
grep -c "^warning" $O/$P-build.log
tail -1 $O/$P-build.log
[ $rc -ne 0 ] && exit $rc
D=/e/crash/victory-scarlett-5080-runs/$P-$1
[ -e $D/victory.exe ] && { echo "$D exists: not overwritten"; exit 8; }
mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && sha256sum $D/victory.exe && echo "installed $D"
trc=0
cargo +1.98.1 test --offline --locked --profile diag -p victory-formats --target-dir $T bcpack > $O/$P-test-formats.log 2>&1 || trc=1
echo "victory-formats bcpack tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/$P-test-formats.log | head -6
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- pipeline:: list::thin:: listpool:: textold:: texture:: inplace:: wcinplace:: watch:: lockmeter:: capture:: hangwatch:: ${GPU_TESTS:-} > $O/$P-test-gpu.log 2>&1 || trc=$((trc+2))
echo "victory-gpu tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/$P-test-gpu.log | head -12
cargo +1.98.1 test --offline --locked --profile diag -p victory-hle --target-dir $T --lib -- dstorage:: xmem:: > $O/$P-test-hle.log 2>&1 || trc=$((trc+4))
echo "victory-hle tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/$P-test-hle.log | head -6
cargo +1.98.1 test --offline --locked --profile diag -p victory --features diagnostics --target-dir $T -- warm:: > $O/$P-test-victory.log 2>&1 || trc=$((trc+8))
echo "victory warm tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/$P-test-victory.log | head -6
if [ -n "${SHADER:-}" ]; then
  cargo +1.98.1 test --offline --locked --profile diag -p victory-shader --target-dir $T --lib -- emit:: > $O/$P-test-shader.log 2>&1 || trc=$((trc+16))
  echo "victory-shader emit tests rc=$trc"; grep -E "test result|FAILED|panicked" $O/$P-test-shader.log | head -6
fi
exit $trc
