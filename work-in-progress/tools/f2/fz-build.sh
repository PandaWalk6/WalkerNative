#!/bin/bash
# fz-build.sh <N> (engineer F2): diag build of branch `freeze2` (worktree candidate-5080-freeze2) installed to
# fz-N, then ONLY the unit tests that do not touch the card (F2's pure tests + pages' pure ones). The card tests
# (GPU=1) run only when no game run is in the slot or about to change. Pattern of ..\i6\all2-build.sh with its own
# target dir. Start ONLY through ..\safe-build.ps1. NOBUILD=1: tests only (no build, no install).
export RUSTUP_HOME=E:/crash/tools/rustup PATH="/e/crash/tools/cargo/bin:$PATH"
T=E:/crash/victory-scarlett-5080/target/freeze2
O=/e/crash/victory-scarlett-5080-runs/fault-sites/tools/f2
cd /e/crash/victory-scarlett-5080-runs/candidate-5080-freeze2 || exit 9
echo "branch $(git rev-parse --abbrev-ref HEAD) at $(git rev-parse --short HEAD); dirty: $(git status --porcelain | wc -l)"
P=fz
if [ -z "${NOBUILD:-}" ]; then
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
  mkdir -p $D && cp $T/diag/victory.exe $D/victory.exe && cp $T/diag/victory.pdb $D/victory.pdb 2>/dev/null; sha256sum $D/victory.exe && echo "installed $D"
fi
trc=0
if [ -n "${GPU:-}" ]; then
  F="pool::pages::tests:: cardbudget::tests::"
  L=$O/$P-test-gpu-card.log
else
  F="pool::pages::tests::the_helper pool::pages::tests::page_heaps_are_not pool::pages::tests::switches pool::pages::tests::regions pool::pages::tests::free_runs cardbudget::tests::the_priority cardbudget::tests::each_notice cardbudget::tests::a_flood"
  L=$O/$P-test-gpu-pure.log
fi
cargo +1.98.1 test --offline --locked --profile diag -p victory-gpu --features diagnostics --target-dir $T --lib -- $F > $L 2>&1 || trc=2
echo "victory-gpu tests ($(basename $L)) rc=$trc"; grep -E "^test |test result|FAILED|panicked|^error" $L | head -20
exit $trc
